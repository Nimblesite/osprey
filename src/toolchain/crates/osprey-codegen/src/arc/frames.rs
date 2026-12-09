//! Ledger regions [GC-ARC-PERCEUS]: a statement or a scope opens a frame, and
//! the owners still in it are released when it closes.
use super::{release_operand, Codegen, Entry};

/// What a ledger frame delimits. A statement's owners die when the statement
/// closes; a scope — the function body, a loop body, a kernel or comparator
/// body — is where a binding made inside it lives. [GC-ARC-PERCEUS]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrameKind {
    Statement,
    Scope,
}

/// Open a region of the given kind.
pub(crate) fn push_frame(cg: &mut Codegen, kind: FrameKind) {
    cg.arc.frames.push(Vec::new());
    cg.arc.kinds.push(kind);
}

/// Close the innermost region: drop every owner it still holds.
pub(crate) fn pop_frame(cg: &mut Codegen) {
    let _ = cg.arc.kinds.pop();
    if let Some(frame) = cg.arc.frames.pop() {
        release_entries(cg, &frame);
    }
}

/// Drop the innermost region's owners on an edge that LEAVES the region early,
/// without closing it — a `filter` rejecting an element branches straight to
/// the loop increment, past the fall-through region close, so the values the
/// map stages produced this iteration would otherwise be abandoned. Safe to
/// pair with the fall-through drop of the same entries: `release_entries`
/// re-nulls each slot and `osp_release(null)` is a no-op. [GC-ARC-PERCEUS]
pub(crate) fn drop_frame_inline(cg: &mut Codegen) {
    if let Some(frame) = cg.arc.frames.pop() {
        release_entries(cg, &frame);
        cg.arc.frames.push(frame);
    }
}

/// Release every frame from `start_depth` up to the innermost frame without
/// mutating the ledger, so a self-TCO back-edge drops per-iteration owners
/// while sibling match arms keep their entries (#507).
pub(crate) fn release_frames_from(cg: &mut Codegen, start_depth: usize) {
    let count = cg.arc.frames.len();
    for depth in (start_depth..count).rev() {
        let slots: Vec<String> = cg
            .arc
            .frames
            .get(depth)
            .map(|frame| frame.iter().rev().map(|e| e.slot.clone()).collect())
            .unwrap_or_default();
        release_exit_slots(cg, &slots);
    }
}

fn release_exit_slots(cg: &mut Codegen, slots: &[String]) {
    for slot in slots {
        let live = cg.emit_reg(format!("load i8*, i8** {slot}"));
        let held = cg.emit_reg(format!("icmp ne i8* {live}, null"));
        let done = cg.open_guard(&held);
        release_operand(cg, &live);
        cg.emit(format!("br label %{done}"));
        cg.start_block(&done);
        cg.emit(format!("store i8* null, i8** {slot}"));
    }
}

/// The function-exit drops: [`release_entries`] with each release behind a null test. On a path
/// where an owner already moved out (an owned argument passed to a self-tail call), its slot is
/// null, so the optimiser sees no call after the recursive one and turns the recursion into a
/// loop: a source-level tail call runs in constant native stack (#507). [GC-ARC-PERCEUS]
pub(super) fn release_exit_entries(cg: &mut Codegen, entries: &[Entry]) {
    let slots: Vec<String> = entries.iter().rev().map(|e| e.slot.clone()).collect();
    release_exit_slots(cg, &slots);
}

/// Emit slot-based drops for `entries`, newest first, re-nulling each slot
/// (loop bodies reuse slots across iterations).
pub(super) fn release_entries(cg: &mut Codegen, entries: &[Entry]) {
    for e in entries.iter().rev() {
        let live = cg.emit_reg(format!("load i8*, i8** {}", e.slot));
        release_operand(cg, &live);
        cg.emit(format!("store i8* null, i8** {}", e.slot));
    }
}
