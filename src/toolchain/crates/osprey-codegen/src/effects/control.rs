//! Continuation handler construction and answer transport.
use super::{
    bind_arm_params, box_codegen_value, build_resuming_env, capture_list_resuming, checked_arm_op,
    coerce_to, declare_coro, declare_stack, emit_drive_fn, op_sig_for, promote_to_result,
    reload_resuming_env, ret_and_exit, return_clause, unbox_coro_value, ArmCap, Codegen,
    CodegenError, Expr, HandlerArm, LType, OpSig, Result, ResumeCodegenContext, Value,
};
use crate::builder::ParamSig;
use crate::cast::coerce_semantic_param;

#[derive(Clone)]
pub(super) struct DriveArm {
    pub(super) op_id: usize,
    pub(super) operation: String,
    pub(super) sig: OpSig,
    pub(super) arm_fn: String,
}

/// The complete runtime shape of the handled expression's answer. Resuming
/// handlers cross an erased `i64` mailbox, so Result and aggregate metadata
/// must travel beside the LLVM scalar type instead of being discarded.
#[derive(Clone)]
pub(super) struct AnswerShape {
    pub(super) ty: LType,
    pub(super) inferred_type: Option<osprey_types::Type>,
    pub(super) owner: Option<String>,
    pub(super) result_inner: Option<LType>,
    pub(super) payload_owner: Option<String>,
}

impl AnswerShape {
    pub(super) fn of(value: &Value) -> Self {
        Self {
            ty: value.ty,
            inferred_type: value.inferred_type.clone(),
            owner: value.osp_ty.clone(),
            result_inner: value.result_inner,
            payload_owner: value.payload_owner.clone(),
        }
    }

    pub(super) fn restore(&self, cg: &mut Codegen, raw: &str) -> Value {
        let mut value =
            unbox_coro_value(cg, raw, self.ty, self.result_inner).with_owner(self.owner.clone());
        value.payload_owner.clone_from(&self.payload_owner);
        value.inferred_type.clone_from(&self.inferred_type);
        value
    }
}

/// Coerce an arm answer without ever erasing a Result. The only
/// representation-changing coercion allowed here is the language's safe
/// `T -> Success(T)` promotion when the handled expression itself is Result.
pub(super) fn coerce_to_answer(
    cg: &mut Codegen,
    value: Value,
    answer: &AnswerShape,
) -> Result<Value> {
    if let Some(inner) = answer.result_inner {
        return promote_to_result(cg, value, inner);
    }
    // An arm that does not `resume` abandons the continuation, so ITS value
    // becomes the whole `handle` block's result. Whether it CAN be that
    // result is settled in inference, where the semantic types still exist
    // (`check_abandoning_arm` in `src/toolchain/crates/osprey-types/src/expr.rs`).
    //
    // A codegen-side guard cannot decide it: whether an arm's answer may
    // BE the region's result is a question about the SOURCE types, which
    // only inference still has. When the region's answer type is `any`,
    // `coerce_to` erases the arm's value into its shape-carrying box
    // ([`crate::anybox`], [TYPE-ANY]) — that boxing is also where the
    // answer's ownership transfer happens; the plain-scalar directions
    // carry no ownership, exactly as `coerce_return` in `lower.rs`.
    if value.ty == LType::Any && answer.ty != LType::Any {
        return Err(CodegenError::invalid(
            "cannot read through an erased `any`: match its structure instead",
        ));
    }
    coerce_to(cg, value, answer.ty)
}

/// A region implementing declared control operations: the handled body runs
/// on a body thread and each `perform` suspends into this host-side dispatcher.
pub(super) fn gen_resuming_handler(
    cg: &mut Codegen,
    target: &super::scope::Target,
    arms: &[HandlerArm],
    body: &Expr,
    return_clause: Option<&Expr>,
    site_ops: &osprey_types::HandlerSite,
) -> Result<Value> {
    declare_stack(cg);
    declare_coro(cg);
    let effect = target.effect.as_str();
    // Same instantiation-mangled runtime key as the non-resuming path.
    // Implements [EFFECTS-GENERIC-RUNTIME].
    let key = crate::effect_generics::runtime_effect_key(cg, effect, &site_ops.effect_args)?;

    let caps = capture_list_resuming(cg, arms, body, return_clause);
    let (env, env_ty) = build_resuming_env(cg, &caps);
    let id = cg.next_handler_id();
    let body_fn = format!("__resume_body_{effect}_{id}");
    let drive_fn = format!("__resume_drive_{effect}_{id}");

    let body_target = if return_clause.is_none()
        && site_ops
            .answer
            .as_ref()
            .is_some_and(|ty| ty.is_named(osprey_types::names::ANY))
    {
        site_ops.answer.as_ref()
    } else {
        site_ops.body.as_ref()
    };
    let body_answer = emit_resuming_body_fn(cg, &body_fn, body, &caps, &env_ty, body_target)?;
    let return_fn = return_clause.map(|_| format!("__handler_return_{effect}_{id}"));
    let mut answer = match (return_clause, return_fn.as_deref()) {
        (Some(clause), Some(name)) => {
            return_clause::emit(cg, name, clause, &body_answer, &caps, &env_ty)?
        }
        _ => body_answer,
    };
    // A normal Success alone cannot describe the error carried by an arm.
    if let Some(checked) = site_ops
        .answer
        .as_ref()
        .filter(|ty| ty.is_named(osprey_types::names::RESULT))
    {
        answer.inferred_type = Some(checked.clone());
    }
    let mut drive_arms = Vec::new();
    for (op_id, arm) in arms.iter().enumerate() {
        let sig = op_sig_for(cg, effect, &arm.operation)?;
        let resolved = checked_arm_op(site_ops, arm)?;
        let suspend_fn = format!("__resume_suspend_{effect}_{}_{id}_{op_id}", arm.operation);
        let arm_fn = format!("__resume_arm_{effect}_{}_{id}_{op_id}", arm.operation);
        emit_suspend_fn(cg, &suspend_fn, op_id, &sig, resolved)?;
        emit_resuming_arm_fn(
            cg,
            arm,
            &ArmFnSpec {
                name: &arm_fn,
                drive_fn: &drive_fn,
                answer: &answer,
                sig: &sig,
                resolved,
                caps: &caps,
                env_ty: &env_ty,
            },
        )?;
        drive_arms.push(DriveArm {
            op_id,
            operation: arm.operation.clone(),
            sig,
            arm_fn,
        });
    }
    emit_drive_fn(cg, &drive_fn, &drive_arms, return_fn.as_deref(), &caps)?;

    let coro = cg.call("i8*", "__osprey_coro_new", "i8*", &[&env]);
    if !super::abort_ctx::is_wasm(cg) {
        let ctx = super::abort_ctx::ctx_ptr(cg);
        cg.call_void("__osprey_coro_set_abort_ctx", "i8*, i8*", &[&coro, &ctx]);
    }
    let activation = cg.call("i32", "__osprey_handler_depth", "", &[]);
    for arm in &drive_arms {
        let suspend_fn = format!(
            "__resume_suspend_{effect}_{}_{id}_{}",
            arm.operation, arm.op_id
        );
        let op_id = cg.operation_id(&key, &arm.operation)?.to_string();
        let fp = cg.emit_reg(format!(
            "bitcast {} @{suspend_fn} to i8*",
            arm.sig.fn_ptr_ty(cg)
        ));
        super::scope::push_handler(cg, &target.instance, [&op_id, &fp, &coro, &activation]);
    }

    let snap = cg.call("i8*", "__osprey_handler_snapshot", "", &[]);
    // The body owns a deep snapshot. Arms execute in the enclosing scope.
    // Implements [EFFECTS-RESUME-NESTING].
    for _ in arms {
        drop(cg.call("i32", "__osprey_handler_pop", "", &[]));
    }
    // The region's end (free the continuation, drop the env and with it the
    // captures) is a finalizer registered before the body starts, so it runs
    // exactly once however the region ends: after its dispatcher answers, or
    // when an outer region abandons this thread during the start or any
    // resume (#470) [GC-ARC-PERCEUS] [MULTI-COST-ABORT].
    cg.call_void("__osprey_coro_region_guard", "i8*, i8*", &[&coro, &env]);
    cg.call_void(
        "__osprey_coro_start",
        "i8*, i64 (i8*)*, i8*, i8*",
        &[&coro, &format!("@{body_fn}"), &env, &snap],
    );
    let boxed = cg.emit_reg(format!("call i64 @{drive_fn}(i8* {env}, i8* {coro})"));
    cg.call_void("__osprey_finalizer_finish", "", &[]);
    let out = answer.restore(cg, &boxed);
    // The body/arm escape-retained its answer at the boxing site: own it before
    // checking abort so an abandoning arm's managed answer is released if
    // cleanup during `abandon_body` raised an abort (`osp_release(null)` is a
    // no-op when `drive_fn` returned 0 on abort). [EFFECTS-FINALLY-TOTAL]
    crate::arc::own(cg, &out);
    super::abort_ctx::check_after_call(cg);
    Ok(out)
}

pub(super) fn emit_resuming_body_fn(
    cg: &mut Codegen,
    name: &str,
    body: &Expr,
    caps: &[ArmCap],
    env_ty: &str,
    checked: Option<&osprey_types::Type>,
) -> Result<AnswerShape> {
    let saved = cg.enter_nested_body(body);
    reload_resuming_env(cg, caps, env_ty);
    let body = crate::expr::gen_body(cg, body)?;
    let body = crate::listlit::escaping(cg, body);
    // A body that only throws never produces a value. Its catch arm still
    // sends the checked answer across the mailbox with its full record layout.
    let body = if let Some(ty @ osprey_types::Type::Record { .. }) = checked {
        let sig = ParamSig::of(&cg.prog, ty);
        let mut value = coerce_semantic_param(cg, body, &sig)?;
        value.inferred_type = Some(ty.clone());
        value
    } else if checked.is_some_and(|ty| ty.is_named(osprey_types::names::ANY)) {
        coerce_to(cg, body, LType::Any)?
    } else {
        body
    };
    let answer = AnswerShape::of(&body);
    let boxed = box_codegen_value(cg, body);
    crate::arc::epilogue(cg, None);
    cg.emit(format!("ret i64 {}", boxed.operand));
    cg.exit_nested_fn(saved, "i64", name, &[(LType::Ptr, String::from("__env"))]);
    Ok(answer)
}

pub(super) fn emit_suspend_fn(
    cg: &mut Codegen,
    name: &str,
    op_id: usize,
    sig: &OpSig,
    resolved: &osprey_types::OpType,
) -> Result<()> {
    let saved = cg.enter_nested_fn();
    cg.abort.set_param(!super::abort_ctx::is_wasm(cg));
    let mut params = vec![(LType::Ptr, String::from("__coro"))];
    for (i, param) in sig.params.iter().cloned().enumerate() {
        params.push((param.ty, format!("__arg{i}")));
    }

    let (args_ptr, kinds_ptr) = if sig.params.is_empty() {
        (String::from("null"), String::from("null"))
    } else {
        crate::effect_mailbox::emit_mailbox_arrays(cg, sig, resolved)?
    };
    let raw = cg.call(
        "i64",
        "__osprey_coro_suspend",
        "i8*, i64, i64*, i8*, i64",
        &[
            "%__coro",
            &op_id.to_string(),
            &args_ptr,
            &kinds_ptr,
            &sig.params.len().to_string(),
        ],
    );
    let ret = unbox_coro_value(cg, &raw, sig.ret, sig.ret_result_inner);
    // `resume(v)` DUPs v into the coro's result mailbox (box_codegen_value),
    // so the value arrives here owned: register it, or the performer's side of
    // every resuming operation leaks it. [GC-ARC-PERCEUS].
    crate::arc::own(cg, &ret);
    ret_and_exit(cg, saved, sig, name, &params, &ret);
    Ok(())
}

pub(super) struct ArmFnSpec<'a> {
    name: &'a str,
    drive_fn: &'a str,
    answer: &'a AnswerShape,
    sig: &'a OpSig,
    resolved: &'a osprey_types::OpType,
    caps: &'a [ArmCap],
    env_ty: &'a str,
}

pub(super) fn emit_resuming_arm_fn(
    cg: &mut Codegen,
    arm: &HandlerArm,
    spec: &ArmFnSpec<'_>,
) -> Result<()> {
    let saved = cg.enter_nested_body(&arm.body);
    cg.begin_nested_debug(spec.name, arm.position);
    reload_resuming_env(cg, spec.caps, spec.env_ty);
    let mut params = vec![
        (LType::Ptr, String::from("__env")),
        (LType::Ptr, String::from("__coro")),
    ];
    bind_arm_params(cg, arm, spec.sig, spec.resolved, &mut params)?;
    let op_return = ParamSig::of(&cg.prog, &spec.resolved.ret);
    cg.resume_ctx = spec.sig.mode.is_control().then(|| ResumeCodegenContext {
        env: String::from("%__env"),
        coro: String::from("%__coro"),
        drive_fn: spec.drive_fn.to_string(),
        answer_ty: spec.answer.ty,
        answer_result_inner: spec.answer.result_inner,
        answer_owner: spec.answer.owner.clone(),
        answer_payload_owner: spec.answer.payload_owner.clone(),
        answer_inferred_type: spec.answer.inferred_type.clone(),
        op_return: op_return.clone(),
    });
    // An arm's answer and the body's both cross the coroutine boundary as the
    // runtime list, so a literal from either reads alike [EFFECTS-HANDLER-ARMS].
    cg.tail.position = spec.sig.mode.is_control();
    let body_raw = crate::expr::gen_body(cg, &arm.body)?;
    let jumped_all = cg.tail.jumped;
    cg.tail = crate::tco::TailState::default();
    if jumped_all || body_raw.is_never() {
        if !cg.cur_block_terminated() {
            cg.emit("unreachable");
        }
        cg.exit_nested_fn(saved, "i64", spec.name, &params);
        return Ok(());
    }
    let body_raw = crate::listlit::escaping(cg, body_raw);
    // Control arms answer the region even when they never invoke resume.
    // Value arms supply the operation result. Implements [EFFECTS-HANDLER-ARMS].
    let body = if spec.sig.mode.is_control() {
        coerce_to_answer(cg, body_raw, spec.answer)?
    } else {
        coerce_semantic_param(cg, body_raw, &op_return)?
    };
    let boxed = box_codegen_value(cg, body);
    crate::arc::epilogue(cg, None);
    cg.emit(format!("ret i64 {}", boxed.operand));
    cg.exit_nested_fn(saved, "i64", spec.name, &params);
    Ok(())
}

pub(crate) fn gen_resume(cg: &mut Codegen, value: Option<&Expr>, is_tail: bool) -> Result<Value> {
    declare_coro(cg);
    let Some(ctx) = cg.resume_ctx.clone() else {
        return Err(CodegenError::invalid("`resume` outside a handler arm"));
    };
    let raw_value = match value {
        Some(expr) => crate::expr::gen_expr(cg, expr)?,
        None => Value::unit(),
    };
    let raw_value = coerce_semantic_param(cg, raw_value, &ctx.op_return)?;
    super::deadline::emit_deadline_poll(cg);
    let boxed_value = box_codegen_value(cg, raw_value);
    if is_tail {
        // Tail-position `resume`: flag deferred continuation on `coro`, unwind
        // this arm frame now, and return the boxed value directly in `i64` (so
        // it stays GC-rooted in `drive`'s registers/stack across mailbox cleanup)
        // while `drive` resumes and continues via `musttail` in O(1) stack and
        // bounded GC/ARC live memory (#812) [MEM-EFFECT-BATON].
        cg.call_void("__osprey_coro_mark_tail_resume", "i8*", &[&ctx.coro]);
        crate::arc::release_frames_from(cg, 0);
        cg.emit(format!("ret i64 {}", boxed_value.operand));
        cg.tail.jumped = true;
        return Ok(Value::never());
    }
    drop(cg.call(
        "i64",
        "__osprey_coro_resume",
        "i8*, i64",
        &[&ctx.coro, &boxed_value.operand],
    ));
    let raw = cg.emit_reg(format!(
        "call i64 @{}(i8* {}, i8* {})",
        ctx.drive_fn, ctx.env, ctx.coro
    ));
    let mut answer = unbox_coro_value(cg, &raw, ctx.answer_ty, ctx.answer_result_inner)
        .with_owner(ctx.answer_owner);
    answer.payload_owner = ctx.answer_payload_owner;
    answer.inferred_type = ctx.answer_inferred_type;
    // Dispatch returns an escape-retained transformed or control answer. Own it
    // before checking abort so an abandoning branch's managed answer is released
    // if cleanup raised an abort [GC-ARC-PERCEUS] [EFFECTS-FINALLY-TOTAL].
    crate::arc::own(cg, &answer);
    super::abort_ctx::check_after_call(cg);
    Ok(answer)
}
