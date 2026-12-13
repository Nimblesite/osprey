//! Fused `match try (...)` / `try (...) ?: fallback` lowering without
//! materializing a heap `Result` or `ArithFault` on the happy path
//! [ARITH-CHECKED] [MULTI-COST-ABORT].

use super::result::{fusible, payload_binder, reads_payload, result_arm};
use super::{bind_value, finish_phi, match_mark, try_emit_arm};
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value};
use osprey_ast::{Expr, MatchArm, Pattern, Stage};

/// Fuse `match try { body } { Success => ... Failure => ... }` when `body`
/// lowers locally with direct arithmetic guards.
pub(super) fn try_fuse_local_try(
    cg: &mut Codegen,
    value: &Expr,
    arms: &[MatchArm],
) -> Result<Option<Value>> {
    let Expr::Handler {
        stage: Stage::Dynamic,
        effect,
        return_clause,
        finally,
        body,
        position,
        ..
    } = value
    else {
        return Ok(None);
    };
    if !crate::effects::is_sealed_arith_try_expr(effect, return_clause.as_deref()) || !fusible(arms)
    {
        return Ok(None);
    }
    let cleanup = finally.as_deref();
    if crate::effects::can_fuse_local_try(cg, body, cleanup) {
        fused_local_try(cg, body, cleanup, arms).map(Some)
    } else {
        fused_abort_try(cg, body, cleanup, *position, arms).map(Some)
    }
}

fn fused_abort_try(
    cg: &mut Codegen,
    body: &Expr,
    cleanup: Option<&Expr>,
    position: Option<osprey_ast::Position>,
    arms: &[MatchArm],
) -> Result<Value> {
    let cleanup = crate::effects::prepare_cleanup(cg, cleanup, position)?;
    let ctx_p = crate::effects::ctx_struct_ptr(cg);
    let id = crate::effects::alloc_activation_id(cg, &ctx_p);
    let arith_p = crate::effects::field_ptr(cg, &ctx_p, 2);
    let prev_arith = cg.emit_reg(format!("load i64, i64* {arith_p}"));
    cg.emit(format!("store i64 {id}, i64* {arith_p}"));

    let unwind_lbl = cg.fresh_label();
    let end = cg.fresh_label();
    let mark = match_mark(cg);
    let mut phi_in = Vec::new();
    crate::arc::push_frame(cg, crate::arc::FrameKind::Scope);
    let slot_start = cg.arc_slot_count;
    cg.abort.regions.push(crate::effects::AbortRegion {
        unwind_label: unwind_lbl.clone(),
    });
    let saved_tail = std::mem::replace(&mut cg.tail.arm_position, false);
    let body_res = crate::expr::gen_body(cg, body);
    cg.tail.arm_position = saved_tail;
    drop(cg.abort.regions.pop());
    let body_val = body_res?;
    let slot_end = cg.arc_slot_count;

    if body_val.is_never() {
        crate::arc::pop_frame(cg);
        cg.emit("unreachable");
    } else {
        cg.emit(format!("store i64 {prev_arith}, i64* {arith_p}"));
        let val = crate::listlit::escaping(cg, body_val);
        crate::arc::detach_or_retain(cg, &val);
        crate::arc::pop_frame(cg);
        crate::effects::run_cleanup_guarding(cg, cleanup, &val)?;
        emit_fused_arm(cg, result_arm(arms, "Success"), &mut phi_in, |cg| {
            crate::arc::own(cg, &val);
            Ok(val)
        })?;
    }

    cg.start_block(&unwind_lbl);
    cg.emit(format!("store i64 {prev_arith}, i64* {arith_p}"));
    crate::arc::release_slot_range(cg, slot_start, slot_end);
    let tgt_p = crate::effects::abort_target_address(cg, Some(&ctx_p));
    let tgt = cg.emit_reg(format!("load i64, {tgt_p}"));
    let is_ours = cg.emit_reg(format!("icmp eq i64 {tgt}, {id}"));
    let outer_lbl = cg.open_guard(&is_ours);
    cg.emit(format!("store i64 0, {tgt_p}"));
    let error = result_arm(arms, "Failure");
    let reads = error.is_some_and(reads_payload);
    let saved_tag = reads.then(|| {
        let op_p = crate::effects::field_ptr(cg, &ctx_p, 3);
        cg.emit_reg(format!("load i64, i64* {op_p}"))
    });
    crate::effects::run_cleanup_guarding(cg, cleanup, &Value::new("0", LType::I64))?;
    emit_fused_arm(cg, error, &mut phi_in, |cg| match &saved_tag {
        Some(tag) => {
            let kind = crate::effects::arith_kind_from_tag(cg, tag)?;
            crate::aggregate::arith_fault_with_kind(cg, kind)
        }
        None => Ok(Value::new("null", LType::Ptr)),
    })?;
    cg.start_block(&outer_lbl);
    crate::effects::forward_outer_abort(cg, &ctx_p, cleanup)?;
    finish_phi(cg, &phi_in, &end, mark)
}

fn fused_local_try(
    cg: &mut Codegen,
    body: &Expr,
    cleanup: Option<&Expr>,
    arms: &[MatchArm],
) -> Result<Value> {
    let cleanup = cleanup.map_or(
        crate::effects::Cleanup::None,
        crate::effects::Cleanup::Inline,
    );
    let end = cg.fresh_label();
    let mark = match_mark(cg);
    let mut phi_in = Vec::new();
    let saved_tail = std::mem::replace(&mut cg.tail.arm_position, false);
    let run = crate::effects::run_local_try_body(cg, body);
    cg.tail.arm_position = saved_tail;
    let run = run?;
    if run.value.is_never() {
        crate::arc::pop_frame(cg);
        cg.emit("unreachable");
    } else {
        let val = crate::listlit::escaping(cg, run.value);
        crate::arc::detach_or_retain(cg, &val);
        crate::arc::pop_frame(cg);
        crate::effects::run_cleanup_guarding(cg, cleanup, &val)?;
        emit_fused_arm(cg, result_arm(arms, "Success"), &mut phi_in, |cg| {
            crate::arc::own(cg, &val);
            Ok(val)
        })?;
    }
    if !run.edges.is_empty() {
        cg.start_block(&run.fault_label);
        let error = result_arm(arms, "Failure");
        let reads = error.is_some_and(reads_payload);
        let kind = if reads {
            Some(crate::effects::local_try_merge_fault_kind(cg, &run.edges)?)
        } else {
            None
        };
        crate::arc::release_slot_range(cg, run.slot_start, run.slot_end);
        crate::effects::run_cleanup_guarding(cg, cleanup, &Value::new("0", LType::I64))?;
        emit_fused_arm(cg, error, &mut phi_in, |cg| match kind {
            Some(kind) => crate::aggregate::arith_fault_with_kind(cg, kind),
            None => Ok(Value::new("null", LType::Ptr)),
        })?;
    }
    finish_phi(cg, &phi_in, &end, mark)
}

/// Whether `let name = rhs; match name { arms }` can fuse directly into
/// `match rhs { arms }` without materializing a heap `Result`
/// ([ARITH-CHECKED] [MULTI-COST-ABORT]).
pub(crate) fn can_fuse_let_result(cg: &Codegen, name: &str, rhs: &Expr, arms: &[MatchArm]) -> bool {
    !cg.emits_debug_info()
        && fusible(arms)
        && arms
            .iter()
            .any(|arm| super::result::is_result_arm(&arm.pattern))
        && is_fusible_result_rhs(cg, rhs)
        && !arms_mention_ident(arms, name)
}

fn is_fusible_result_rhs(cg: &Codegen, rhs: &Expr) -> bool {
    match rhs {
        Expr::Handler {
            stage: Stage::Dynamic,
            effect,
            return_clause,
            finally: None,
            ..
        } => crate::effects::is_sealed_arith_try_expr(effect, return_clause.as_deref()),
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } if named_arguments.is_empty() && arguments.len() == 2 => {
            matches!(
                crate::expr::unapplied(function),
                Expr::Identifier(callee)
                    if matches!(callee.as_str(), "checkedAdd" | "checkedSub" | "checkedMul")
                        && !crate::builtin_values::shadowed(cg, callee)
            )
        }
        _ => false,
    }
}

fn arms_mention_ident(arms: &[MatchArm], name: &str) -> bool {
    arms.iter().any(|arm| {
        if osprey_ast::freevars::pattern_bindings(&arm.pattern)
            .iter()
            .any(|bound| bound == name)
        {
            return false;
        }
        let mut free = std::collections::BTreeSet::new();
        osprey_ast::freevars::free_idents(&arm.body, &mut free);
        free.contains(name)
    })
}

fn emit_fused_arm(
    cg: &mut Codegen,
    arm: Option<&MatchArm>,
    phi_in: &mut Vec<(Value, String)>,
    make_bound: impl FnOnce(&mut Codegen) -> Result<Value>,
) -> Result<()> {
    let Some(arm) = arm else {
        cg.emit("unreachable");
        return Ok(());
    };
    try_emit_arm(cg, arm, phi_in, |cg| {
        let bound = make_bound(cg)?;
        if matches!(arm.pattern, Pattern::Constructor { .. })
            && let Some(f) = payload_binder(arm)
        {
            bind_value(cg, f.clone(), bound);
        }
        Ok(())
    })
}
