//! `finally => cleanup`: a handler activation's cleanup runs exactly once when
//! the activation ends. It is registered on the runtime's per-thread finalizer
//! stack before the activation starts, so normal completion runs it after the
//! return clause and a dropped continuation runs it while unwinding the body
//! thread. Either way it runs outside its own activation and consumes its env.
//! Implements [EFFECTS-FINALIZATION] and [MULTI-COST-ABORT].

use super::{
    build_resuming_env, caps_from_names, free_idents, reload_resuming_env, ArmCap, BTreeSet,
};
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value};
use osprey_ast::{Expr, Position};

/// Lower `activation` with `cleanup` as its finalizer and answer its value.
pub(super) fn guarded(
    cg: &mut Codegen,
    cleanup: &Expr,
    position: Option<Position>,
    activation: impl FnOnce(&mut Codegen) -> Result<Value>,
) -> Result<Value> {
    push_cleanup(cg, cleanup, position)?;
    let unwind = cg.fresh_label();
    let slot_start = cg.arc_slot_count;
    crate::arc::push_frame(cg, crate::arc::FrameKind::Scope);
    cg.abort.regions.push(super::AbortRegion {
        unwind_label: unwind.clone(),
    });
    let answer = activation(cg);
    drop(cg.abort.regions.pop());
    let answer = answer?;
    let slot_end = cg.arc_slot_count;
    if answer.is_never() {
        crate::arc::pop_frame(cg);
        cg.emit("unreachable");
        unwind_guarded(cg, &unwind, slot_start, slot_end)?;
        let dead = cg.fresh_label();
        cg.start_block(&dead);
        return Ok(Value::never());
    }
    let escaped = crate::listlit::escaping(cg, answer);
    crate::arc::detach_entry(cg, &escaped.operand);
    crate::arc::pop_frame(cg);
    super::run_cleanup_guarding(cg, super::Cleanup::Runtime, &escaped)?;
    let done = cg.fresh_label();
    cg.emit(format!("br label %{done}"));
    unwind_guarded(cg, &unwind, slot_start, slot_end)?;
    cg.start_block(&done);
    crate::arc::own(cg, &escaped);
    Ok(escaped)
}

fn unwind_guarded(
    cg: &mut Codegen,
    unwind: &str,
    slot_start: usize,
    slot_end: usize,
) -> Result<()> {
    cg.start_block(unwind);
    crate::arc::release_slot_range(cg, slot_start, slot_end);
    let ctx_p = super::ctx_struct_ptr(cg);
    super::forward_outer_abort(cg, &ctx_p, super::Cleanup::Runtime)
}

/// Push `cleanup` onto the runtime finalizer stack so coroutine abandonment
/// runs it exactly once and releases its captured environment.
pub(super) fn push_cleanup(
    cg: &mut Codegen,
    cleanup: &Expr,
    position: Option<Position>,
) -> Result<()> {
    let mut names = BTreeSet::new();
    free_idents(cleanup, &mut names);
    let caps = caps_from_names(cg, names);
    let (env, env_ty) = build_resuming_env(cg, &caps);
    let name = format!("__handler_finally_{}", cg.next_handler_id());
    emit_cleanup_fn(cg, &name, cleanup, position, &caps, &env_ty)?;
    cg.call_void(
        "__osprey_finalizer_push",
        "void (i8*)*, i8*",
        &[&format!("@{name}"), &env],
    );
    Ok(())
}

/// Pop and execute the innermost runtime finalizer once, forwarding any abort
/// it raised into the enclosing abort context.
pub(super) fn finish_cleanup(cg: &mut Codegen) {
    cg.call_void("__osprey_finalizer_finish", "", &[]);
    super::abort_ctx::check_after_call(cg);
}

/// `void @name(i8* %__env)`: evaluate the cleanup against its captures and
/// shared `OspAbortCtx*` in slot 0, releasing `%__env` once on both normal and
/// abort exits.
fn emit_cleanup_fn(
    cg: &mut Codegen,
    name: &str,
    cleanup: &Expr,
    position: Option<Position>,
    caps: &[ArmCap],
    env_ty: &str,
) -> Result<()> {
    let saved = cg.enter_nested_body(cleanup);
    cg.begin_nested_debug(name, position);
    // Cleanup cannot resume the continuation it outlives.
    let outer_resume = cg.resume_ctx.take();
    reload_resuming_env(cg, caps, env_ty);
    crate::arc::own(cg, &Value::new("%__env", LType::Ptr));
    let body = crate::expr::gen_body(cg, cleanup);
    cg.resume_ctx = outer_resume;
    drop(body?);
    crate::arc::epilogue(cg, None);
    cg.emit("ret void");
    cg.exit_nested_fn(saved, "void", name, &[(LType::Ptr, String::from("__env"))]);
    Ok(())
}
