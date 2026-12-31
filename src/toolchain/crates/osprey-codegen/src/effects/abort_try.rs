//! Inline evidence-passing lowering for cross-call `try { body } finally { cleanup }`
//! and shared inline finalizer helpers [ERR-MODEL-SEVEN] [MULTI-COST-ABORT].

use super::abort_ctx::{abort_target_address, alloc_activation_id, ctx_struct_ptr, field_ptr};
use super::captures::{capture_list, ValueEnv};
use super::landing::{abort_exit_label, landing_at};
use super::local_try::{attach_answer_type, resolved_inner};
use super::scope::Target;
use super::{arm_scope, declare_stack, return_clause};
use crate::arc::FrameKind;
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value, RESULT_STRUCT};
use crate::tco::TailPosition;
use osprey_ast::{Expr, HandlerArm, Position};
use osprey_types::HandlerSite;

/// How a handler's `finally` cleanup executes: inline (zero runtime stack
/// overhead when the program has no suspending `control once`), or via the
/// runtime finalizer stack so coroutine abandonment also runs it once.
#[derive(Clone, Copy)]
pub(crate) enum CleanupPath<'a> {
    None,
    Inline(&'a Expr),
    Runtime,
}

/// A handler's `finally`, and whether what the handler answers with is a timed
/// worker's result, which is committed before the cleanup runs [ERR-DEADLINE].
#[derive(Clone, Copy)]
pub(crate) struct Cleanup<'a> {
    pub(crate) path: CleanupPath<'a>,
    pub(crate) last: bool,
}

impl<'a> Cleanup<'a> {
    pub(crate) const fn runtime(last: bool) -> Self {
        Cleanup {
            path: CleanupPath::Runtime,
            last,
        }
    }

    /// `cleanup`, if there is one, lowered where the handler ends.
    pub(crate) fn inline(cleanup: Option<&'a Expr>, last: bool) -> Self {
        let path = cleanup.map_or(CleanupPath::None, CleanupPath::Inline);
        Cleanup { path, last }
    }

    pub(crate) fn is_some(self) -> bool {
        !matches!(self.path, CleanupPath::None)
    }
}

/// Ready the `finally` of a handler that is lowered at `cg.tail.position`, where
/// its body is then lowered too, unless a return clause still follows the body.
pub(crate) fn prepare_cleanup<'a>(
    cg: &mut Codegen,
    [return_clause, cleanup]: [Option<&'a Expr>; 2],
    position: Option<Position>,
) -> Result<Cleanup<'a>> {
    let last = cg.tail.position.last;
    cg.tail.position.last &= return_clause.is_none();
    match cleanup {
        Some(expr) if crate::arc::program_has_control(cg) => {
            super::finally::push_cleanup(cg, expr, position)?;
            Ok(Cleanup::runtime(last))
        }
        _ => Ok(Cleanup::inline(cleanup, last)),
    }
}

/// Lower cross-call `try { body }` (with optional `finally { cleanup }`) inline
/// via `ctx->arith_target`, with no coroutine and no runtime handler lookup.
pub(super) fn gen_abort_try(
    cg: &mut Codegen,
    body: &Expr,
    cleanup: Option<&Expr>,
    position: Option<Position>,
    site_ops: &HandlerSite,
) -> Result<Value> {
    let cleanup = prepare_cleanup(cg, [None, cleanup], position)?;
    let ctx_p = ctx_struct_ptr(cg);
    let id = alloc_activation_id(cg, &ctx_p);
    let arith_p = field_ptr(cg, &ctx_p, 2);
    let prev_arith = cg.emit_reg(format!("load i64, i64* {arith_p}"));
    cg.emit(format!("store i64 {id}, i64* {arith_p}"));

    let unwind_lbl = cg.fresh_label();
    let outer_mark = crate::arc::frame_mark(cg);
    crate::arc::open_conditional(cg, outer_mark);
    crate::arc::push_frame(cg, FrameKind::Scope);
    let (body_val, slots) = landing_at(cg, &unwind_lbl, |cg| crate::expr::gen_body(cg, body))?;
    let inner = resolved_inner(&body_val, site_ops);

    let done = cg.fresh_label();
    let ok_edge = finish_try_normal(cg, body_val, inner, &arith_p, &prev_arith, cleanup, &done)?;

    cg.start_block(&unwind_lbl);
    cg.emit(format!("store i64 {prev_arith}, i64* {arith_p}"));
    crate::arc::release_slot_range(cg, slots);
    let err = finish_try_unwind(cg, &ctx_p, &id, inner, cleanup, &done)?;

    cg.start_block(&done);
    crate::arc::close_conditional(cg);
    Ok(join_try_result(cg, ok_edge, err, inner, site_ops))
}

fn finish_try_normal(
    cg: &mut Codegen,
    body_val: Value,
    inner: LType,
    arith_p: &str,
    prev_arith: &str,
    cleanup: Cleanup<'_>,
    done: &str,
) -> Result<Option<(Value, String)>> {
    if body_val.is_never() {
        crate::arc::pop_frame(cg);
        cg.emit("unreachable");
        return Ok(None);
    }
    cg.emit(format!("store i64 {prev_arith}, i64* {arith_p}"));
    let escaped = crate::listlit::escaping(cg, body_val);
    let ok = crate::result::make_ok(cg, escaped, inner)?;
    crate::arc::detach_entry(cg, &ok.operand);
    crate::arc::pop_frame(cg);
    run_cleanup_guarding(cg, cleanup, &ok)?;
    let from = cg.snapshot_to(done);
    Ok(Some((ok, from)))
}

fn finish_try_unwind(
    cg: &mut Codegen,
    ctx_p: &str,
    id: &str,
    inner: LType,
    cleanup: Cleanup<'_>,
    done: &str,
) -> Result<(Value, String)> {
    let tgt_p = abort_target_address(cg, Some(ctx_p));
    let tgt = cg.emit_reg(format!("load i64, {tgt_p}"));
    let is_ours = cg.emit_reg(format!("icmp eq i64 {tgt}, {id}"));
    let outer_lbl = cg.open_guard(&is_ours);
    cg.emit(format!("store i64 0, {tgt_p}"));
    let err = build_arith_failure(cg, ctx_p, inner, cleanup)?;
    let from_err = cg.snapshot_to(done);

    cg.start_block(&outer_lbl);
    forward_outer_abort(cg, ctx_p, cleanup)?;
    Ok((err, from_err))
}

pub(crate) fn build_arith_failure(
    cg: &mut Codegen,
    ctx_p: &str,
    inner: LType,
    cleanup: Cleanup<'_>,
) -> Result<Value> {
    let op_p = field_ptr(cg, ctx_p, 3);
    let tag = cg.emit_reg(format!("load i64, i64* {op_p}"));
    let kind_ptr = arith_kind_from_tag(cg, &tag)?;
    crate::arc::push_frame(cg, FrameKind::Statement);
    let fault = crate::aggregate::arith_fault_with_kind(cg, kind_ptr)?;
    let err = crate::result::make_error(cg, fault)?;
    let out = Value::result(err.operand, inner);
    crate::arc::detach_entry(cg, &out.operand);
    crate::arc::pop_frame(cg);
    run_cleanup_guarding(cg, cleanup, &out)?;
    Ok(out)
}

pub(crate) fn arith_kind_from_tag(cg: &mut Codegen, tag: &str) -> Result<String> {
    let ovf = crate::aggregate::arith_kind_singleton(cg, osprey_types::names::ARITH_OVERFLOW)?;
    let div =
        crate::aggregate::arith_kind_singleton(cg, osprey_types::names::ARITH_DIVIDE_BY_ZERO)?;
    let rem =
        crate::aggregate::arith_kind_singleton(cg, osprey_types::names::ARITH_REMAINDER_BY_ZERO)?;
    let is_ovf = cg.emit_reg(format!("icmp eq i64 {tag}, 0"));
    let is_div = cg.emit_reg(format!("icmp eq i64 {tag}, 1"));
    let div_or_rem = cg.emit_reg(format!("select i1 {is_div}, i8* {div}, i8* {rem}"));
    let kind = cg.emit_reg(format!("select i1 {is_ovf}, i8* {ovf}, i8* {div_or_rem}"));
    cg.mark_rodata(&kind);
    Ok(kind)
}

fn join_try_result(
    cg: &mut Codegen,
    ok_edge: Option<(Value, String)>,
    (mut err, from_err): (Value, String),
    inner: LType,
    site_ops: &HandlerSite,
) -> Value {
    let Some((ok, from_ok)) = ok_edge else {
        attach_answer_type(&mut err, site_ops);
        crate::arc::own(cg, &err);
        return err;
    };
    let joined = cg.emit_reg(format!(
        "phi {RESULT_STRUCT}* [ {}, %{from_ok} ], [ {}, %{from_err} ]",
        ok.operand, err.operand
    ));
    let mut out = Value::result(joined, inner).with_payload_owner(ok.payload_owner);
    out.result_payload_type = ok.result_payload_type;
    attach_answer_type(&mut out, site_ops);
    crate::arc::own(cg, &out);
    out
}

/// Lower `cleanup` here. It is lowered once for each way out of its region, so
/// what it owns or gives away belongs to that way alone.
fn run_cleanup(cg: &mut Codegen, cleanup: Cleanup<'_>) -> Result<()> {
    match cleanup.path {
        CleanupPath::Inline(expr) => {
            let mark = crate::arc::frame_mark(cg);
            crate::arc::open_conditional(cg, mark);
            let ran = super::deadline::shielded(cg, |cg| crate::expr::gen_body(cg, expr));
            crate::arc::close_conditional(cg);
            drop(ran?);
        }
        CleanupPath::Runtime => super::finally::finish_cleanup(cg),
        CleanupPath::None => {}
    }
    Ok(())
}

/// Run `cleanup` where the handler's answer is ready: the answer of a timed
/// worker is in time if it is so now, however long the cleanup takes [ERR-DEADLINE].
pub(super) fn run_after_answer(cg: &mut Codegen, cleanup: Cleanup<'_>) -> Result<()> {
    if cleanup.last && cleanup.is_some() {
        super::answer::commit_answer(cg);
    }
    run_cleanup(cg, cleanup)
}

/// Run `cleanup` inline while protecting an already-detached `keep` value in a
/// temporary frame so `keep` releases if `cleanup` itself ever aborts.
pub(crate) fn run_cleanup_guarding(
    cg: &mut Codegen,
    cleanup: Cleanup<'_>,
    keep: &Value,
) -> Result<()> {
    if !cleanup.is_some() {
        return Ok(());
    }
    crate::arc::push_frame(cg, FrameKind::Statement);
    crate::arc::own(cg, keep);
    run_after_answer(cg, cleanup)?;
    crate::arc::detach_entry(cg, &keep.operand);
    crate::arc::pop_frame(cg);
    Ok(())
}

/// Run `cleanup` while an outer abort is in flight: save `(target, op, payload,
/// drop_fn)`, clear `target`, execute `cleanup`, then restore and forward (or
/// drop the superseded outer payload if `cleanup` raises a new abort).
pub(crate) fn forward_outer_abort(
    cg: &mut Codegen,
    ctx_p: &str,
    cleanup: Cleanup<'_>,
) -> Result<()> {
    if cleanup.is_some() {
        run_cleanup_preserving_abort(cg, ctx_p, cleanup)?;
    }
    branch_to_outer_abort(cg, ctx_p);
    Ok(())
}

pub(crate) fn branch_to_outer_abort(cg: &mut Codegen, ctx_p: &str) {
    if matches!(
        cg.abort.abi,
        super::arith_tag::FnAbortAbi::ArithTag | super::arith_tag::FnAbortAbi::SwiftError
    ) && cg.abort.regions.is_empty()
    {
        forward_ctx_abort_to_arith_abi(cg, ctx_p);
        return;
    }
    let outer = abort_exit_label(cg);
    cg.emit(format!("br label %{outer}"));
}

fn forward_ctx_abort_to_arith_abi(cg: &mut Codegen, ctx_p: &str) {
    let tgt_p = abort_target_address(cg, Some(ctx_p));
    let tgt = cg.emit_reg(format!("load i64, {tgt_p}"));
    let is_arith = is_outer_arith_target(cg, ctx_p, &tgt);
    let non_arith = cg.open_guard(&is_arith);
    clear_wasm_target(cg, &tgt_p);
    let op_p = field_ptr(cg, ctx_p, 3);
    let op = cg.emit_reg(format!("load i64, i64* {op_p}"));
    let tag = cg.emit_reg(format!("add i64 {op}, 1"));
    exit_to_arith_abi(cg, &tag);
    cg.start_block(&non_arith);
    let is_deadline = cg.emit_reg(format!("icmp eq i64 {tgt}, 1"));
    let bad_lbl = cg.open_guard(&is_deadline);
    clear_wasm_target(cg, &tgt_p);
    exit_to_arith_abi(cg, "4");
    cg.start_block(&bad_lbl);
    super::abort_ctx::emit_unhandled_die(cg, "Abort", "unhandled");
}

fn is_outer_arith_target(cg: &mut Codegen, ctx_p: &str, tgt: &str) -> String {
    if !super::abort_ctx::is_wasm(cg) {
        return cg.emit_reg(format!("icmp eq i64 {tgt}, 2"));
    }
    let arith_p = field_ptr(cg, ctx_p, 2);
    let arith_tgt = cg.emit_reg(format!("load i64, i64* {arith_p}"));
    let nz = cg.emit_reg(format!("icmp ne i64 {tgt}, 0"));
    let eq = cg.emit_reg(format!("icmp eq i64 {tgt}, {arith_tgt}"));
    cg.emit_reg(format!("and i1 {nz}, {eq}"))
}

fn clear_wasm_target(cg: &mut Codegen, tgt_p: &str) {
    if super::abort_ctx::is_wasm(cg) {
        cg.emit(format!("store i64 0, {tgt_p}"));
    }
}

fn exit_to_arith_abi(cg: &mut Codegen, tag: &str) {
    if cg.abort.abi == super::arith_tag::FnAbortAbi::SwiftError {
        let err_p = cg.emit_reg(format!("inttoptr i64 {tag} to i8*"));
        cg.emit(format!("store i8* {err_p}, i8** %__arith_err"));
    } else {
        let pred = cg.cur_block().to_owned();
        cg.abort.arith_exit_edges.push((pred, tag.to_owned()));
    }
    cg.abort.used_abort_exit = true;
    cg.emit("br label %__abort.exit");
}

fn run_cleanup_preserving_abort(cg: &mut Codegen, ctx_p: &str, cleanup: Cleanup<'_>) -> Result<()> {
    let tgt_p = abort_target_address(cg, Some(ctx_p));
    let op_p = field_ptr(cg, ctx_p, 3);
    let pay_p = field_ptr(cg, ctx_p, 4);
    let drop_p = field_ptr(cg, ctx_p, 5);
    let s_tgt = cg.emit_reg(format!("load i64, {tgt_p}"));
    let s_op = cg.emit_reg(format!("load i64, i64* {op_p}"));
    let s_pay = cg.emit_reg(format!("load i64, i64* {pay_p}"));
    let s_drop = cg.emit_reg(format!("load void (i8*)*, void (i8*)** {drop_p}"));
    cg.emit(format!("store i64 0, {tgt_p}"));
    cg.emit(format!("store void (i8*)* null, void (i8*)** {drop_p}"));

    let fin_abort = cg.fresh_label();
    let fin_done = cg.fresh_label();
    crate::arc::push_frame(cg, FrameKind::Scope);
    let ((), slots) = landing_at(cg, &fin_abort, |cg| run_cleanup(cg, cleanup))?;
    crate::arc::pop_frame(cg);
    cg.emit(format!("store i64 {s_tgt}, {tgt_p}"));
    cg.emit(format!("store i64 {s_op}, i64* {op_p}"));
    cg.emit(format!("store i64 {s_pay}, i64* {pay_p}"));
    cg.emit(format!("store void (i8*)* {s_drop}, void (i8*)** {drop_p}"));
    cg.emit(format!("br label %{fin_done}"));

    cg.start_block(&fin_abort);
    crate::arc::release_slot_range(cg, slots);
    drop_saved_payload(cg, &s_drop, &s_pay);
    branch_to_outer_abort(cg, ctx_p);
    cg.start_block(&fin_done);
    Ok(())
}

fn drop_saved_payload(cg: &mut Codegen, drop_fn: &str, payload: &str) {
    let has_drop = cg.emit_reg(format!("icmp ne void (i8*)* {drop_fn}, null"));
    let skip = cg.open_guard(&has_drop);
    let ptr = cg.emit_reg(format!("inttoptr i64 {payload} to i8*"));
    cg.emit(format!("call void {drop_fn}(i8* {ptr})"));
    cg.emit(format!("br label %{skip}"));
    cg.start_block(&skip);
}

/// `work`, a clause of the handler that ends with its answer, before `cleanup`.
pub(super) fn run_with_finally_guard(
    cg: &mut Codegen,
    cleanup: Cleanup<'_>,
    ctx_p: &str,
    work: impl FnOnce(&mut Codegen) -> Result<Value>,
) -> Result<Value> {
    let work = |cg: &mut Codegen| cg.standing(TailPosition::within(cleanup.last), work);
    if !cleanup.is_some() {
        return work(cg);
    }
    let fin_unwind = cg.fresh_label();
    let (val, slots) = landing_at(cg, &fin_unwind, work)?;
    let cont = cg.fresh_label();
    cg.emit(format!("br label %{cont}"));
    cg.start_block(&fin_unwind);
    forward_unwound(cg, slots, ctx_p, cleanup)?;
    cg.start_block(&cont);
    Ok(val)
}

fn forward_unwound(
    cg: &mut Codegen,
    slots: std::ops::Range<usize>,
    ctx_p: &str,
    cleanup: Cleanup<'_>,
) -> Result<()> {
    crate::arc::release_slot_range(cg, slots);
    forward_outer_abort(cg, ctx_p, cleanup)
}

/// Guard a value-only handler region so an abort inside `body` pops the runtime
/// value handlers, releases the captured env, runs `finally`, and forwards.
pub(super) fn gen_value_handler_guarded(
    cg: &mut Codegen,
    target: &Target,
    arms: &[HandlerArm],
    body: &Expr,
    clauses: [Option<&Expr>; 2],
    position: Option<Position>,
    site_ops: &HandlerSite,
) -> Result<Value> {
    declare_stack(cg);
    let [return_clause, _] = clauses;
    let cleanup = prepare_cleanup(cg, clauses, position)?;
    let effect = target.effect.as_str();
    let key = crate::effect_generics::runtime_effect_key(cg, effect, &site_ops.effect_args)?;
    let caps = capture_list(cg, arms);
    let value_arms: Vec<&HandlerArm> = arms.iter().collect();
    let emitted = arm_scope::emit(cg, effect, &value_arms, site_ops, &caps)?;
    let entered = emitted.scoped().then(|| arm_scope::Entered::here(cg));
    let env = emitted.install(cg, &key, &target.instance, &caps, entered.as_ref())?;

    let unwind_lbl = cg.fresh_label();
    let (val, slots) = landing_at(cg, &unwind_lbl, |cg| crate::expr::gen_expr(cg, body))?;

    let done = cg.fresh_label();
    let out = if val.is_never() {
        cg.emit("unreachable");
        Value::never()
    } else {
        pop_value_env(cg, arms.len(), &env);
        let cp = if cleanup.is_some() {
            ctx_struct_ptr(cg)
        } else {
            String::new()
        };
        let applied = run_with_finally_guard(cg, cleanup, &cp, |cg| {
            return_clause::apply(cg, return_clause, val)
        })?;
        run_cleanup_guarding(cg, cleanup, &applied)?;
        cg.emit(format!("br label %{done}"));
        applied
    };

    cg.start_block(&unwind_lbl);
    pop_value_env(cg, arms.len(), &env);
    crate::arc::release_slot_range(cg, slots);
    let unwind_cp = ctx_struct_ptr(cg);
    forward_outer_abort(cg, &unwind_cp, cleanup)?;

    cg.start_block(&done);
    Ok(out)
}

fn pop_value_env(cg: &mut Codegen, count: usize, env: &ValueEnv) {
    for _ in 0..count {
        drop(cg.emit_reg("call i32 @__osprey_handler_pop()"));
    }
    env.release(cg);
}
