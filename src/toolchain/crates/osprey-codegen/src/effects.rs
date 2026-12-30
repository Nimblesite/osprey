//! Declared operations, scoped handler activation, and typed requests.
//! Each `handle` arm becomes a top-level handler function; entering the
//! `handle` pushes those functions onto the C runtime's handler stack
//! (`__osprey_handler_push_scoped`, keyed by an interned operation id) and leaving pops
//! them, so a `perform` in any (even forward-referenced) function resolves the
//! innermost active handler dynamically via `__osprey_handler_lookup` and an
//! indirect call. Operation declarations select value substitution or explicit
//! continuation control; arm bodies never determine an operation's mode.

use crate::builder::{CellSlot, Codegen, ParamSig, ResumeCodegenContext};
use crate::cast::coerce_to;
use crate::conv::unbox_from_i64;
use crate::error::{CodegenError, Result};
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use crate::types::{ltype_of, result_inner};
use osprey_ast::freevars::free_idents;
use osprey_ast::{AstNode, Expr, HandlerArm, Stmt};
use osprey_types::ProgramTypes;
use std::collections::{BTreeSet, HashSet};

mod abort_ctx;
mod abort_handler;
mod abort_lookup;
mod abort_try;
mod answer;
mod arith_tag;
mod arith_trace;
mod arm_scope;
mod c_bridge;
mod captures;
mod control;
mod deadline;
mod drive;
mod finally;
mod landing;
mod local_try;
mod requests;
mod return_clause;
mod scope;
mod turns;
pub(crate) mod wasm_primitive;
pub(crate) use abort_ctx::{
    abort_target_address, alloc_activation_id, callee_symbol, check_after_call, ctx_ptr,
    ctx_struct_ptr, field_ptr, finish_function_abort, is_wasm, raise_user_abort, AbortCtxSource,
    AbortFnState, AbortModuleState,
};
pub(crate) use abort_try::{
    arith_kind_from_tag, branch_to_outer_abort, build_arith_failure, forward_outer_abort,
    prepare_cleanup, run_cleanup_guarding, Clauses, Cleanup,
};
pub(crate) use answer::{ask, ask_in, pass_answer, pass_answer_to_value};
pub(crate) use arith_tag::{
    call_arith_abi_callee, declared_user_ret_spelling, emit_fn_return, is_arith_operation,
    monofn_abort_abi, record_mutual_recursion, try_ctx_tail_call, user_fn_abort_abi, FnAbortAbi,
};
pub(crate) use arith_trace::record_arith_trace_site;
pub(crate) use c_bridge::{emit_c_entry_thunk, emit_library_wrapper, wrap_c_closure_cell};
use captures::{
    build_resuming_env, caps_from_names, capture_list_resuming, reload_env, reload_resuming_env,
    ArmCap,
};
pub(crate) use captures::{captured_mut_vars, captured_mut_vars_in_stmts};
pub(crate) use control::gen_resume;
use control::{gen_resuming_handler, AnswerShape, DriveArm};
pub(crate) use deadline::{
    emit_deadline_expired_check, emit_deadline_poll, emit_timed_thunk_body, emit_turn_missed_abort,
    fn_needs_deadline_poll, record_deadlines,
};
use drive::emit_drive_fn;
pub(crate) use landing::{close_landing, first_slot_of_landing, landing_at, open_landing};
pub(crate) use local_try::{
    first_slot_of_try, run_local_try_body, try_branch_local_fault, LocalFault, LocalTryTarget,
};
pub(crate) use requests::{gen_arithmetic_request, gen_perform};
pub(crate) use scope::{gen_instance, gen_mask, DEFAULT_INSTANCE};

/// A parsed effect-operation signature: parameter types, the result LLVM type,
/// and (when the result is `Result<T, _>`) the success inner type. A generic
/// effect's type-parameter slots are ERASED — they travel as boxed `i64` and
/// the `*_erased` flags mark which slots must box/unbox at the boundaries.
/// Implements [EFFECTS-GENERIC-RUNTIME].
#[derive(Clone)]
pub(crate) struct OpSig {
    pub params: Vec<ParamSig>,
    pub ret: LType,
    pub ret_result_inner: Option<LType>,
    /// Per-parameter: whether the declared type is an effect type parameter.
    pub param_erased: Vec<bool>,
    /// Whether the declared result is an effect type parameter.
    pub ret_erased: bool,
    /// The operation's DECLARED mode. A control operation's arms are emitted
    /// through the coroutine path that can capture a continuation; a value
    /// operation's arms are plain functions returning the operation's result.
    /// Implements [EFFECTS-HANDLER-ARMS].
    pub mode: osprey_ast::OperationMode,
}

impl OpSig {
    fn word_param() -> ParamSig {
        ParamSig {
            ty: LType::I64,
            result_inner: None,
            fiber: None,
            inferred_type: None,
        }
    }

    pub(crate) fn param(&self, index: usize) -> Result<ParamSig> {
        self.params.get(index).cloned().ok_or_else(|| {
            CodegenError::invalid(format!("operation has no parameter at index {index}"))
        })
    }

    pub(crate) fn param_is_erased(&self, index: usize) -> Result<bool> {
        self.param_erased.get(index).copied().ok_or_else(|| {
            CodegenError::invalid("operation parameter is missing its erasure metadata")
        })
    }

    /// The handler function's LLVM return-type spelling (the Result block
    /// pointer for a Result result, else the plain type).
    fn ret_ty(&self) -> String {
        crate::llty::ret_spelling(self.ret, self.ret_result_inner)
    }

    /// The handler function-pointer type. On native every arm takes a hidden
    /// leading `(i8* ctx, i8* env)`; on wasm32 only `i8* env`.
    fn fn_ptr_ty(&self, cg: &Codegen) -> String {
        let mut parts = if is_wasm(cg) {
            vec!["i8*".to_string()]
        } else {
            vec!["i8*".to_string(), "i8*".to_string()]
        };
        parts.extend(self.params.iter().map(|param| param.ty.to_string()));
        format!("{} ({})*", self.ret_ty(), parts.join(", "))
    }
}

/// Emit `ret <ty> <operand>` for `ret` and close out the nested function whose
/// LLVM return type matches `sig`.
fn ret_and_exit(
    cg: &mut Codegen,
    saved: crate::builder::SavedFn,
    sig: &OpSig,
    name: &str,
    params: &[(LType, String)],
    ret: &Value,
) {
    // Nested-function epilogue: the return transfers +1, owned locals drop
    // [GC-ARC-PERCEUS].
    crate::arc::epilogue(cg, Some(ret));
    cg.emit(format!("ret {} {}", ret.llvm_ty(), ret.operand));
    cg.exit_nested_fn(saved, &sig.ret_ty(), name, params);
}

/// Bind each of an arm's operation parameters as an SSA value (`%name`, typed
/// from the checked `sig`) and append it to the emitted `params`
/// list. An erased (generic) slot arrives as a boxed `i64` and is unboxed to
/// the type inference resolved for this handle site. Implements
/// [EFFECTS-GENERIC-RUNTIME].
fn bind_arm_params(
    cg: &mut Codegen,
    arm: &HandlerArm,
    sig: &OpSig,
    resolved: &osprey_types::OpType,
    params: &mut Vec<(LType, String)>,
) -> Result<()> {
    if arm.params.len() != sig.params.len() || resolved.params.len() != sig.params.len() {
        return Err(CodegenError::invalid(
            "handler parameter arity differs from its checked operation",
        ));
    }
    for (i, pname) in arm.params.iter().enumerate() {
        let param = sig.param(i)?;
        let erased = sig.param_is_erased(i)?;
        // The REGISTER is positional and compiler-namespaced, never the
        // source binder: a binder spelled `entry` would collide with the
        // function's `entry:` block label and clang refused the module —
        // the same rule user-function parameters follow ([FLAVOR-IR-EQUIV],
        // [`crate::llty::param_register`]).
        let reg = format!("%__arm{i}");
        let bound = match resolved.params.get(i).filter(|_| erased) {
            Some(rt) => crate::effect_generics::unbox_erased(cg, &reg, rt),
            None => crate::cast::incoming_param(
                cg,
                reg.clone(),
                param.clone(),
                resolved
                    .params
                    .get(i)
                    .and_then(|t| crate::types::owner_name(&cg.prog, t)),
            ),
        };
        cg.emit_debug_param(pname, &bound, params.len());
        cg.bind(pname.clone(), bound);
        params.push((param.ty, format!("__arm{i}")));
    }
    Ok(())
}

/// Build an [`OpSig`] from inference's resolved operation signature — the one
/// source of truth for effect types (no string re-parsing in the backend).
pub(crate) fn op_sig_of(prog: &ProgramTypes, op: &osprey_types::OpType) -> OpSig {
    // A slot mentioning a type parameter ANYWHERE (a bare `T` or a nested
    // `Result<T, string>`) is erased: it travels as one boxed `i64`, boxed
    // and unboxed against each site's resolved instantiation — a nested
    // parameter changes the slot's concrete shape per instantiation just as
    // a top-level one does. Implements [EFFECTS-GENERIC-RUNTIME].
    let ret_erased = osprey_types::has_type_var(&op.ret);
    let inner = if ret_erased {
        None
    } else {
        result_inner(&op.ret)
    };
    let ret = if ret_erased {
        LType::I64
    } else if inner.is_some() {
        LType::Ptr
    } else {
        ltype_of(&op.ret)
    };
    OpSig {
        params: op
            .params
            .iter()
            .map(|t| {
                if osprey_types::has_type_var(t) {
                    OpSig::word_param()
                } else {
                    ParamSig::of(prog, t)
                }
            })
            .collect(),
        ret,
        ret_result_inner: inner,
        param_erased: op.params.iter().map(osprey_types::has_type_var).collect(),
        ret_erased,
        mode: op.mode,
    }
}

/// Operation types and modes must come from the checked declaration.
fn op_sig_for(cg: &Codegen, effect: &str, operation: &str) -> Result<OpSig> {
    let key = format!("{effect}.{operation}");
    cg.prog
        .effects
        .get(effect)
        .and_then(|operations| operations.get(operation))
        .map(|operation| op_sig_of(&cg.prog, operation))
        .ok_or_else(|| CodegenError::invalid(format!("missing checked effect operation `{key}`")))
}

fn checked_arm_op<'a>(
    site: &'a osprey_types::HandlerSite,
    arm: &HandlerArm,
) -> Result<&'a osprey_types::OpType> {
    site.ops.get(&arm.operation).ok_or_else(|| {
        CodegenError::invalid(format!(
            "handler arm `{}` has no checked operation",
            arm.operation
        ))
    })
}

fn declare_stack(cg: &mut Codegen) {
    cg.add_extern("declare i32 @__osprey_handler_depth()");
    cg.add_extern("declare i32 @__osprey_handler_push_scoped(i32, i8*, i8*, i32)");
    cg.add_extern("declare i32 @__osprey_handler_pop()");
    cg.add_extern("declare i8* @__osprey_handler_lookup(i32)");
    cg.add_extern("declare i8* @__osprey_handler_lookup_env(i32)");
    cg.add_extern("declare i8* @__osprey_handler_suspend_scope(i32)");
    cg.add_extern("declare void @__osprey_handler_restore_scope(i8*)");
}

/// Branch on a null handler pointer: print `unhandled effect: <key>.<op>` and
/// exit, so a missed lookup fails loudly instead of calling null. Implements
/// [EFFECTS-GENERIC-RUNTIME]. A symbolic build aborts instead, because the
/// engine counts a clean `exit` as a finished path and an `abort` as an error
/// [SYMEX-CODEGEN].
fn emit_unhandled_guard(cg: &mut Codegen, raw: &str, lookup_key: &str, operation: &str) {
    let stop = if cg.symbolic {
        "call void @abort()"
    } else {
        "call void @exit(i32 1)"
    };
    cg.add_extern("declare i32 @puts(i8*)");
    cg.add_extern(if cg.symbolic {
        "declare void @abort()"
    } else {
        "declare void @exit(i32)"
    });
    let msg = cg.string_constant(&format!("unhandled effect: {lookup_key}.{operation}"));
    let is_null = cg.emit_reg(format!("icmp eq i8* {raw}, null"));
    let ok_lbl = cg.open_guard(&is_null);
    drop(cg.emit_reg(format!("call i32 @puts(i8* {})", msg.operand)));
    cg.emit(stop);
    cg.emit("unreachable");
    cg.start_block(&ok_lbl);
}

fn declare_coro(cg: &mut Codegen) {
    cg.add_extern("declare i8* @__osprey_coro_new(i8*)");
    cg.add_extern("declare void @__osprey_coro_set_abort_ctx(i8*, i8*)");
    cg.add_extern("declare void @__osprey_coro_start(i8*, i64 (i8*)*, i8*, i8*)");
    cg.add_extern("declare i64 @__osprey_coro_suspend(i8*, i64, i64*, i8*, i64)");
    cg.add_extern("declare i64 @__osprey_coro_resume(i8*, i64)");
    cg.add_extern("declare i64 @__osprey_coro_mark_tail_resume(i8*)");
    cg.add_extern("declare i64 @__osprey_coro_take_tail_resume(i8*)");
    cg.add_extern("declare i64 @__osprey_coro_done(i8*)");
    cg.add_extern("declare i8* @__osprey_coro_take_args(i8*)");
    cg.add_extern("declare i64 @__osprey_coro_mail_op(i8*)");
    cg.add_extern("declare i64 @__osprey_coro_mail_arg(i8*, i64)");
    cg.add_extern("declare void @__osprey_coro_mail_free(i8*)");
    cg.add_extern("declare i64 @__osprey_coro_result(i8*)");
    cg.add_extern("declare void @__osprey_coro_abort(i8*)");
    cg.add_extern("declare i8* @__osprey_handler_snapshot()");
}

/// Install a handler activation, finalized by its `finally` clause when it has
/// one ([EFFECTS-FINALIZATION]).
pub(crate) fn gen_handler(
    cg: &mut Codegen,
    effect: &str,
    arms: &[HandlerArm],
    body: &Expr,
    clauses: Clauses<'_>,
    position: Option<osprey_ast::Position>,
) -> Result<Value> {
    let Clauses {
        return_clause,
        cleanup,
        last,
    } = clauses;
    let target = scope::target(cg, effect, position)?;
    let site_ops = crate::effect_generics::site_handler_ops(cg, position)?;
    if is_sealed_arith_try(&target, return_clause) {
        return lower_arith_try(cg, body, cleanup, position, &site_ops, last);
    }
    let has_suspending = arms
        .iter()
        .any(|arm| cg.is_suspending_control_op(&target.effect, &arm.operation));
    if has_suspending {
        let run = |cg: &mut Codegen| {
            gen_resuming_handler(cg, &target, arms, body, return_clause, &site_ops)
        };
        return match cleanup {
            Some(cleanup) => finally::guarded(cg, cleanup, position, last, run),
            None => run(cg),
        };
    }
    let has_abort = arms
        .iter()
        .any(|arm| cg.is_abort_op(&target.effect, &arm.operation));
    if has_abort {
        return abort_handler::gen_abort_handler(
            cg, &target, arms, body, clauses, position, &site_ops,
        );
    }
    abort_try::gen_value_handler_guarded(cg, &target, arms, body, clauses, position, &site_ops)
}

pub(crate) fn is_sealed_arith_try_expr(effect: &str, return_clause: Option<&Expr>) -> bool {
    osprey_ast::effect_name::base(effect) == osprey_ast::ARITH_EFFECT
        && matches!(
            return_clause,
            Some(Expr::Lambda { parameters, .. })
                if matches!(parameters.as_slice(), [p] if p.name == osprey_ast::TRY_VALUE_BINDER
                    || p.name
                        .strip_prefix(osprey_ast::TRY_VALUE_BINDER)
                        .is_some_and(|s| s.starts_with("$stage")))
        )
}

pub(crate) fn can_fuse_local_try(cg: &Codegen, body: &Expr, cleanup: Option<&Expr>) -> bool {
    local_try::can_lower_locally(cg, osprey_ast::ARITH_EFFECT, body, DEFAULT_INSTANCE)
        && (cleanup.is_none()
            || (!local_try::body_has_outer_control(cg, body)
                && !crate::arc::program_has_control(cg)))
}

pub(crate) fn local_try_merge_fault_kind(
    cg: &mut Codegen,
    edges: &[(String, LocalFault)],
) -> Result<String> {
    local_try::merge_fault_kind(cg, edges)
}

fn is_sealed_arith_try(target: &scope::Target, return_clause: Option<&Expr>) -> bool {
    target.effect == osprey_ast::ARITH_EFFECT
        && target.instance == DEFAULT_INSTANCE
        && is_sealed_arith_try_expr(&target.effect, return_clause)
}

fn lower_arith_try(
    cg: &mut Codegen,
    body: &Expr,
    cleanup: Option<&Expr>,
    position: Option<osprey_ast::Position>,
    site_ops: &osprey_types::HandlerSite,
    last: bool,
) -> Result<Value> {
    if local_try::can_lower_locally(cg, osprey_ast::ARITH_EFFECT, body, DEFAULT_INSTANCE) {
        let run = |cg: &mut Codegen| {
            cg.tail.position.last = last;
            local_try::gen_local_try(cg, body, site_ops)
        };
        return match cleanup {
            Some(cleanup)
                if !local_try::body_has_outer_control(cg, body)
                    && !crate::arc::program_has_control(cg) =>
            {
                let result = run(cg)?;
                abort_try::run_after_answer(cg, Cleanup::inline(Some(cleanup), last))?;
                Ok(result)
            }
            Some(_) => abort_try::gen_abort_try(cg, body, cleanup, position, site_ops, last),
            None => run(cg),
        };
    }
    abort_try::gen_abort_try(cg, body, cleanup, position, site_ops, last)
}

/// Emit the arm with its captured environment followed by the operation's
/// parameters. Answers whether an abort can leave the arm.
fn emit_handler_fn(
    cg: &mut Codegen,
    name: &str,
    arm: &HandlerArm,
    sig: &OpSig,
    resolved: &osprey_types::OpType,
    caps: &[ArmCap],
    env_ty: &str,
) -> Result<bool> {
    let saved = cg.enter_nested_body(&arm.body);
    cg.abort.set_param(!is_wasm(cg));
    cg.begin_nested_debug(name, arm.position);
    let mut params = vec![(LType::Ptr, String::from("__env"))];
    reload_env(cg, caps, env_ty);
    bind_arm_params(cg, arm, sig, resolved, &mut params)?;
    turns::enter_value(cg, &arm.body, caps);
    let body = crate::expr::gen_body(cg, &arm.body)?;
    let ret = fit_handler_return(cg, body, sig, &resolved.ret)?;
    let aborts = cg.abort.used_abort_exit;
    ret_and_exit(cg, saved, sig, name, &params, &ret);
    Ok(aborts)
}

/// Adapt the semantic payload before retaining an erased operation's return.
fn fit_handler_return(
    cg: &mut Codegen,
    body: Value,
    sig: &OpSig,
    resolved: &osprey_types::Type,
) -> Result<Value> {
    if !sig.ret_erased {
        let signature = ParamSig::of(&cg.prog, resolved);
        return crate::cast::coerce_semantic_param(cg, body, &signature);
    }
    let adapted = crate::effect_generics::adapt_erased(cg, body, resolved)?;
    Ok(box_codegen_value(cg, adapted))
}

/// Carry `value` into a `Result<inner, _>` answer slot: repack one that is
/// already a Result, else apply the language's safe `T -> Success(T)`
/// promotion. Never erases a discriminant.
fn promote_to_result(cg: &mut Codegen, value: Value, inner: LType) -> Result<Value> {
    if value.result_inner.is_some() {
        crate::result::repack_to_inner(cg, value, inner)
    } else {
        crate::result::make_ok(cg, value, inner)
    }
}

pub(crate) fn box_codegen_value(cg: &mut Codegen, value: Value) -> Value {
    // Every effect-boundary boxing erases pointer-ness from the ARC drop
    // walk: dup so the unboxing side owns +1 [GC-ARC-PERCEUS].
    crate::arc::escape_retain(cg, &value);
    crate::conv::box_to_i64(cg, value)
}

pub(crate) fn unbox_coro_value(
    cg: &mut Codegen,
    raw: &str,
    ty: LType,
    result_inner: Option<LType>,
) -> Value {
    if let Some(inner) = result_inner {
        let ptr = cg.emit_reg(format!("inttoptr i64 {raw} to i8*"));
        let struct_ty = crate::llty::RESULT_STRUCT;
        let typed = cg.emit_reg(format!("bitcast i8* {ptr} to {struct_ty}*"));
        return Value::result(typed, inner);
    }
    unbox_from_i64(cg, raw, ty)
}
