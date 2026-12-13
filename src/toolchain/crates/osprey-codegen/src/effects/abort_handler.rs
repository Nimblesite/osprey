//! Inline evidence-passing lowering for user `control abort` handlers and
//! abort-guarded value handlers [ERR-MODEL-SEVEN] [MULTI-COST-ABORT].

use super::abort_ctx::{
    abort_target_address, alloc_activation_id, ctx_struct_ptr, field_ptr, AbortRegion,
    ABORT_HANDLER_TY,
};
use super::abort_try::{
    forward_outer_abort, prepare_cleanup, run_cleanup_guarding, run_with_finally_guard, Cleanup,
};
use super::captures::{build_env, capture_list, ValueEnv};
use super::control::{coerce_to_answer, AnswerShape};
use super::local_try::attach_answer_type;
use super::scope::{push_handler, Target};
use super::{checked_arm_op, declare_stack, emit_handler_fn, op_sig_for, return_clause, OpSig};
use crate::arc::FrameKind;
use crate::builder::{Codegen, ParamSig};
use crate::conv::unbox_from_i64;
use crate::error::{CodegenError, Result};
use crate::llty::{Value, RESULT_STRUCT};
use osprey_ast::{Expr, HandlerArm, Position};
use osprey_types::{HandlerSite, OpType};

struct AbortArmInfo<'a> {
    idx: usize,
    arm: &'a HandlerArm,
    sig: OpSig,
    resolved: &'a OpType,
}

/// Lower a `handle` whose control arms are all `control abort -> never` (with
/// optional sibling value arms, `return` clause, and `finally`) inline via
/// stack `OspAbortHandler` nodes, zero coroutines.
pub(super) fn gen_abort_handler(
    cg: &mut Codegen,
    target: &Target,
    arms: &[HandlerArm],
    body: &Expr,
    clauses: [Option<&Expr>; 2],
    position: Option<Position>,
    site_ops: &HandlerSite,
) -> Result<Value> {
    let [return_clause, cleanup_expr] = clauses;
    let cleanup = prepare_cleanup(cg, cleanup_expr, position)?;
    let effect = target.effect.as_str();
    let key = crate::effect_generics::runtime_effect_key(cg, effect, &site_ops.effect_args)?;
    let (abort_arms, value_arms) = partition_arms(cg, effect, arms, site_ops)?;

    let ctx_p = ctx_struct_ptr(cg);
    let id = alloc_activation_id(cg, &ctx_p);
    let handlers_p = field_ptr(cg, &ctx_p, 6);
    let prev_handlers =
        push_abort_nodes(cg, &handlers_p, &key, &target.instance, &id, &abort_arms)?;
    let val_state = push_value_siblings(cg, target, &key, &value_arms)?;

    let unwind_lbl = cg.fresh_label();
    let outer_mark = crate::arc::frame_mark(cg);
    crate::arc::open_conditional(cg, outer_mark);
    crate::arc::push_frame(cg, FrameKind::Scope);
    let slot_start = cg.arc_slot_count;
    cg.abort.regions.push(AbortRegion {
        unwind_label: unwind_lbl.clone(),
    });
    let body_res = crate::expr::gen_body(cg, body);
    drop(cg.abort.regions.pop());
    let body_val = body_res?;
    let slot_end = cg.arc_slot_count;

    let mut answer = initial_answer_shape(cg, &body_val, return_clause, site_ops);
    let done = cg.fresh_label();
    let mut edges: Vec<(Value, String)> = Vec::new();
    if body_val.is_never() {
        crate::arc::pop_frame(cg);
        cg.emit("unreachable");
    } else {
        restore_handlers(cg, &handlers_p, &prev_handlers, val_state.as_ref());
        let normal = finish_abort_normal(
            cg,
            body_val,
            return_clause,
            cleanup,
            &ctx_p,
            &mut answer,
            site_ops,
        )?;
        let from = cg.snapshot_to(&done);
        edges.push((normal, from));
    }

    cg.start_block(&unwind_lbl);
    restore_handlers(cg, &handlers_p, &prev_handlers, val_state.as_ref());
    crate::arc::release_slot_range(cg, slot_start, slot_end);
    let dispatch = AbortDispatch {
        ctx_p: &ctx_p,
        id: &id,
        cleanup,
        done: &done,
    };
    emit_abort_dispatch(cg, &dispatch, &abort_arms, &mut answer, &mut edges)?;

    cg.start_block(&done);
    crate::arc::close_conditional(cg);
    Ok(join_handler_edges(cg, edges, answer, site_ops))
}

type ValueArm<'a> = (&'a HandlerArm, OpSig, &'a OpType);
type PartitionedArms<'a> = (Vec<AbortArmInfo<'a>>, Vec<ValueArm<'a>>);

fn partition_arms<'a>(
    cg: &Codegen,
    effect: &str,
    arms: &'a [HandlerArm],
    site_ops: &'a HandlerSite,
) -> Result<PartitionedArms<'a>> {
    let mut abort_arms = Vec::new();
    let mut value_arms = Vec::new();
    for arm in arms {
        let sig = op_sig_for(cg, effect, &arm.operation)?;
        let resolved = checked_arm_op(site_ops, arm)?;
        if sig.mode.is_control() {
            let idx = abort_arms.len();
            abort_arms.push(AbortArmInfo {
                idx,
                arm,
                sig,
                resolved,
            });
        } else {
            value_arms.push((arm, sig, resolved));
        }
    }
    Ok((abort_arms, value_arms))
}

fn push_abort_nodes(
    cg: &mut Codegen,
    handlers_p: &str,
    key: &str,
    instance: &str,
    id: &str,
    arms: &[AbortArmInfo<'_>],
) -> Result<String> {
    let prev = cg.emit_reg(format!("load i8*, i8** {handlers_p}"));
    let mut head = prev.clone();
    for info in arms {
        let op_id = cg.operation_id(key, &info.arm.operation)?;
        head = link_abort_node(cg, &head, op_id, info.idx, instance, id);
    }
    cg.emit(format!("store i8* {head}, i8** {handlers_p}"));
    Ok(prev)
}

pub(super) fn link_abort_node(
    cg: &mut Codegen,
    prev: &str,
    op_id: u32,
    arm_idx: usize,
    instance: &str,
    activation_id: &str,
) -> String {
    let node = cg.hoist_slot(ABORT_HANDLER_TY);
    let p0 = cg.emit_reg(format!(
        "getelementptr {ABORT_HANDLER_TY}, {ABORT_HANDLER_TY}* {node}, i32 0, i32 0"
    ));
    let p1 = cg.emit_reg(format!(
        "getelementptr {ABORT_HANDLER_TY}, {ABORT_HANDLER_TY}* {node}, i32 0, i32 1"
    ));
    let p2 = cg.emit_reg(format!(
        "getelementptr {ABORT_HANDLER_TY}, {ABORT_HANDLER_TY}* {node}, i32 0, i32 2"
    ));
    let p3 = cg.emit_reg(format!(
        "getelementptr {ABORT_HANDLER_TY}, {ABORT_HANDLER_TY}* {node}, i32 0, i32 3"
    ));
    let p4 = cg.emit_reg(format!(
        "getelementptr {ABORT_HANDLER_TY}, {ABORT_HANDLER_TY}* {node}, i32 0, i32 4"
    ));
    cg.emit(format!("store i8* {prev}, i8** {p0}"));
    cg.emit(format!("store i32 {op_id}, i32* {p1}"));
    cg.emit(format!("store i32 {arm_idx}, i32* {p2}"));
    cg.emit(format!("store i64 {instance}, i64* {p3}"));
    cg.emit(format!("store i64 {activation_id}, i64* {p4}"));
    cg.emit_reg(format!("bitcast {ABORT_HANDLER_TY}* {node} to i8*"))
}

fn push_value_siblings(
    cg: &mut Codegen,
    target: &Target,
    key: &str,
    value_arms: &[(&HandlerArm, OpSig, &OpType)],
) -> Result<Option<(usize, ValueEnv)>> {
    if value_arms.is_empty() {
        return Ok(None);
    }
    declare_stack(cg);
    let raw_arms: Vec<HandlerArm> = value_arms.iter().map(|(a, _, _)| (*a).clone()).collect();
    let caps = capture_list(cg, &raw_arms);
    let (env, env_ty) = build_env(cg, &caps, cg.ownership.on);
    let activation = cg.call("i32", "__osprey_handler_depth", "", &[]);
    for (arm, sig, resolved) in value_arms {
        let hid = cg.next_handler_id();
        let fn_name = format!("__handler_{}_{}_{hid}", target.effect, arm.operation);
        emit_handler_fn(cg, &fn_name, arm, sig, resolved, &caps, &env_ty)?;
        let op_id = cg.operation_id(key, &arm.operation)?.to_string();
        let fp = cg.emit_reg(format!("bitcast {} @{fn_name} to i8*", sig.fn_ptr_ty(cg)));
        push_handler(
            cg,
            &target.instance,
            [&op_id, &fp, &env.pointer, &activation],
        );
    }
    Ok(Some((value_arms.len(), env)))
}

fn restore_handlers(
    cg: &mut Codegen,
    handlers_p: &str,
    prev_handlers: &str,
    val_state: Option<&(usize, ValueEnv)>,
) {
    cg.emit(format!("store i8* {prev_handlers}, i8** {handlers_p}"));
    if let Some((count, env)) = val_state {
        for _ in 0..*count {
            drop(cg.emit_reg("call i32 @__osprey_handler_pop()"));
        }
        env.release(cg);
    }
}

fn initial_answer_shape(
    cg: &Codegen,
    body_val: &Value,
    return_clause: Option<&Expr>,
    site_ops: &HandlerSite,
) -> Option<AnswerShape> {
    if let Some(checked) = site_ops.answer.as_ref()
        && crate::types::abi_shape_concrete(checked)
    {
        return Some(answer_shape_from_type(cg, checked));
    }
    if return_clause.is_none() && !body_val.is_never() {
        return Some(AnswerShape::of(body_val));
    }
    None
}

fn answer_shape_from_type(cg: &Codegen, ty: &osprey_types::Type) -> AnswerShape {
    let sig = ParamSig::of(&cg.prog, ty);
    let owner = crate::types::owner_name(&cg.prog, ty);
    let payload_owner = crate::types::result_payload_owner(&cg.prog, ty);
    AnswerShape {
        ty: sig.ty,
        inferred_type: Some(ty.clone()),
        owner,
        result_inner: sig.result_inner,
        payload_owner,
    }
}

fn finish_abort_normal(
    cg: &mut Codegen,
    body_val: Value,
    return_clause: Option<&Expr>,
    cleanup: Cleanup<'_>,
    ctx_p: &str,
    answer: &mut Option<AnswerShape>,
    site_ops: &HandlerSite,
) -> Result<Value> {
    let body_val = crate::listlit::escaping(cg, body_val);
    let val = run_with_finally_guard(cg, cleanup, ctx_p, |cg| {
        let applied = return_clause::apply(cg, return_clause, body_val)?;
        let escaped = crate::listlit::escaping(cg, applied);
        if let Some(shape) = answer.as_ref() {
            coerce_to_answer(cg, escaped, shape)
        } else {
            let mut shape = AnswerShape::of(&escaped);
            if let Some(checked) = site_ops
                .answer
                .as_ref()
                .filter(|ty| ty.is_named(osprey_types::names::RESULT))
            {
                shape.inferred_type = Some(checked.clone());
            }
            *answer = Some(shape);
            Ok(escaped)
        }
    })?;
    crate::arc::detach_or_retain(cg, &val);
    crate::arc::pop_frame(cg);
    run_cleanup_guarding(cg, cleanup, &val)?;
    Ok(val)
}

struct AbortDispatch<'a> {
    ctx_p: &'a str,
    id: &'a str,
    cleanup: Cleanup<'a>,
    done: &'a str,
}

fn emit_abort_dispatch(
    cg: &mut Codegen,
    dispatch: &AbortDispatch<'_>,
    arms: &[AbortArmInfo<'_>],
    answer: &mut Option<AnswerShape>,
    edges: &mut Vec<(Value, String)>,
) -> Result<()> {
    let tgt_p = abort_target_address(cg, Some(dispatch.ctx_p));
    let tgt = cg.emit_reg(format!("load i64, {tgt_p}"));
    let is_ours = cg.emit_reg(format!("icmp eq i64 {tgt}, {}", dispatch.id));
    let outer_lbl = cg.open_guard(&is_ours);
    cg.emit(format!("store i64 0, {tgt_p}"));
    let op_p = field_ptr(cg, dispatch.ctx_p, 3);
    let pay_p = field_ptr(cg, dispatch.ctx_p, 4);
    let drop_p = field_ptr(cg, dispatch.ctx_p, 5);
    let op = cg.emit_reg(format!("load i64, i64* {op_p}"));
    let payload = cg.emit_reg(format!("load i64, i64* {pay_p}"));
    cg.emit(format!("store void (i8*)* null, void (i8*)** {drop_p}"));

    let arm_labels: Vec<String> = arms.iter().map(|_| cg.fresh_label()).collect();
    let bad_lbl = cg.fresh_label();
    let cases = arm_labels
        .iter()
        .enumerate()
        .map(|(i, lbl)| format!("i64 {i}, label %{lbl}"))
        .collect::<Vec<_>>()
        .join(" ");
    cg.emit(format!("switch i64 {op}, label %{bad_lbl} [ {cases} ]"));

    for (info, lbl) in arms.iter().zip(&arm_labels) {
        cg.start_block(lbl);
        lower_abort_arm(cg, dispatch, info, &payload, answer, edges)?;
    }
    cg.start_block(&bad_lbl);
    cg.emit("unreachable");

    cg.start_block(&outer_lbl);
    forward_outer_abort(cg, dispatch.ctx_p, dispatch.cleanup)
}

fn lower_abort_arm(
    cg: &mut Codegen,
    dispatch: &AbortDispatch<'_>,
    info: &AbortArmInfo<'_>,
    payload: &str,
    answer: &mut Option<AnswerShape>,
    edges: &mut Vec<(Value, String)>,
) -> Result<()> {
    cg.push_scope();
    crate::arc::push_frame(cg, FrameKind::Scope);
    bind_abort_payload(cg, info, payload)?;
    let arm_val = run_with_finally_guard(cg, dispatch.cleanup, dispatch.ctx_p, |cg| {
        crate::expr::gen_body(cg, &info.arm.body)
    })?;
    if arm_val.is_never() {
        crate::arc::pop_frame(cg);
        cg.pop_scope();
        cg.emit("unreachable");
        return Ok(());
    }
    let escaped = crate::listlit::escaping(cg, arm_val);
    let fitted = if let Some(shape) = answer.as_ref() {
        coerce_to_answer(cg, escaped, shape)?
    } else {
        *answer = Some(AnswerShape::of(&escaped));
        escaped
    };
    crate::arc::detach_or_retain(cg, &fitted);
    crate::arc::pop_frame(cg);
    cg.pop_scope();
    run_cleanup_guarding(cg, dispatch.cleanup, &fitted)?;
    let from = cg.snapshot_to(dispatch.done);
    edges.push((fitted, from));
    Ok(())
}

fn bind_abort_payload(cg: &mut Codegen, info: &AbortArmInfo<'_>, payload: &str) -> Result<()> {
    let count = info.arm.params.len();
    if count != info.sig.params.len() || count != info.resolved.params.len() {
        return Err(CodegenError::invalid(
            "abort handler parameter arity differs from its checked operation",
        ));
    }
    match count {
        0 => Ok(()),
        1 => {
            let val = unpack_one_param(cg, info, 0, payload)?;
            crate::arc::own(cg, &val);
            if let Some(name) = info.arm.params.first() {
                cg.bind(name.clone(), val);
            }
            Ok(())
        }
        _ => unpack_multi_params(cg, info, payload),
    }
}

fn unpack_one_param(
    cg: &mut Codegen,
    info: &AbortArmInfo<'_>,
    index: usize,
    raw: &str,
) -> Result<Value> {
    let erased = info.sig.param_is_erased(index)?;
    let resolved_ty = info
        .resolved
        .params
        .get(index)
        .ok_or_else(|| CodegenError::invalid("missing resolved abort parameter type"))?;
    if erased {
        return Ok(crate::effect_generics::unbox_erased(cg, raw, resolved_ty));
    }
    let param = info.sig.param(index)?;
    let mut val = unbox_from_i64(cg, raw, param.ty);
    if let Some(inner) = param.result_inner {
        let ptr = cg.emit_reg(format!("inttoptr i64 {raw} to i8*"));
        let typed = cg.emit_reg(format!("bitcast i8* {ptr} to {RESULT_STRUCT}*"));
        val = Value::result(typed, inner);
    }
    let owner = crate::types::owner_name(&cg.prog, resolved_ty);
    val = val.with_owner(owner);
    val.inferred_type = Some(resolved_ty.clone());
    Ok(val)
}

fn unpack_multi_params(cg: &mut Codegen, info: &AbortArmInfo<'_>, payload: &str) -> Result<()> {
    let slot_tys: Vec<String> = info
        .sig
        .params
        .iter()
        .map(|p| crate::llty::ret_spelling(p.ty, p.result_inner))
        .collect();
    let sty = format!("{{ {} }}", slot_tys.join(", "));
    let raw = cg.emit_reg(format!("inttoptr i64 {payload} to i8*"));
    let blk = cg.emit_reg(format!("bitcast i8* {raw} to {sty}*"));
    for (i, ((pname, ty), resolved_ty)) in info
        .arm
        .params
        .iter()
        .zip(&slot_tys)
        .zip(&info.resolved.params)
        .enumerate()
    {
        let ptr = cg.emit_reg(format!("getelementptr {sty}, {sty}* {blk}, i32 0, i32 {i}"));
        let loaded = cg.emit_reg(format!("load {ty}, {ty}* {ptr}"));
        if ty.ends_with('*') {
            cg.emit(format!("store {ty} null, {ty}* {ptr}"));
        }
        let val = if info.sig.param_is_erased(i)? {
            crate::effect_generics::unbox_erased(cg, &loaded, resolved_ty)
        } else {
            let param = info.sig.param(i)?;
            let owner = crate::types::owner_name(&cg.prog, resolved_ty);
            let mut v = crate::cast::incoming_param(cg, loaded, param, owner);
            v.inferred_type = Some(resolved_ty.clone());
            v
        };
        crate::arc::own(cg, &val);
        cg.bind(pname.clone(), val);
    }
    crate::arc::release_operand(cg, &raw);
    Ok(())
}

fn join_handler_edges(
    cg: &mut Codegen,
    edges: Vec<(Value, String)>,
    answer: Option<AnswerShape>,
    site_ops: &HandlerSite,
) -> Value {
    if edges.is_empty() {
        cg.emit("unreachable");
        let dead = cg.fresh_label();
        cg.start_block(&dead);
        return Value::never();
    }
    if edges.len() == 1 {
        let Some((mut only, _)) = edges.into_iter().next() else {
            return Value::never();
        };
        attach_answer_type(&mut only, site_ops);
        crate::arc::own(cg, &only);
        return only;
    }
    let Some((first, _)) = edges.first() else {
        return Value::never();
    };
    let llvm_ty = first.llvm_ty();
    let pairs: Vec<String> = edges
        .iter()
        .map(|(v, b)| format!("[ {}, %{b} ]", v.operand))
        .collect();
    let reg = cg.emit_reg(format!("phi {llvm_ty} {}", pairs.join(", ")));
    let mut out = match answer {
        Some(shape) => match shape.result_inner {
            Some(inner) => Value::result(reg, inner).with_payload_owner(shape.payload_owner),
            None => Value::new(reg, shape.ty).with_owner(shape.owner),
        },
        None => Value::new(reg, first.ty).with_owner(first.osp_ty.clone()),
    };
    out.inferred_type = site_ops
        .answer
        .clone()
        .or_else(|| first.inferred_type.clone());
    crate::arc::own(cg, &out);
    out
}
