//! Native logical turns over handler arms that capture mutable cells.
use super::{ArmCap, Codegen, Expr};
use osprey_ast::Stmt;

pub(super) fn has_mutable_captures(caps: &[ArmCap]) -> bool {
    caps.iter()
        .any(|capture| matches!(capture, ArmCap::Cell { .. }))
}

pub(super) fn budget(cg: &mut Codegen) -> &'static str {
    if !cg.abort_mod.has_timed_spawn {
        return "null";
    }
    cg.add_extern("declare i64 @fiber_deadline_remaining_ms()");
    "@fiber_deadline_remaining_ms"
}

pub(super) fn enter_value(cg: &mut Codegen, body: &Expr, caps: &[ArmCap]) {
    if super::is_wasm(cg) || !has_mutable_captures(caps) {
        return;
    }
    if cg.abort_mod.has_timed_spawn || !non_publishing(cg, body) {
        let budget = budget(cg);
        let acquired = cg.call("i32", "__osprey_handler_turn_enter", "i64 ()*", &[budget]);
        super::emit_turn_missed_abort(cg, &acquired);
        return;
    }
    let shared = cg.call("i32", "osp_mem_is_multithreaded", "", &[]);
    let need_turn = cg.emit_reg(format!("icmp ne i32 {shared}, 0"));
    let body_label = cg.open_guard(&need_turn);
    drop(cg.call("i32", "__osprey_handler_turn_enter", "i64 ()*", &["null"]));
    cg.emit(format!("br label %{body_label}"));
    cg.start_block(&body_label);
}

// Direct assignments may write the cell but cannot publish a thread unless
// their operands can execute effects, callbacks or other non-pure calls.
fn non_publishing(cg: &Codegen, body: &Expr) -> bool {
    let pure = |expr| !crate::arc::expr_may_mutate(cg, expr);
    let Expr::Block {
        statements, value, ..
    } = body
    else {
        return pure(body);
    };
    statements.iter().all(|stmt| match stmt {
        Stmt::Assignment { value, .. } => pure(value),
        _ => false,
    }) && value.as_deref().is_none_or(pure)
}
