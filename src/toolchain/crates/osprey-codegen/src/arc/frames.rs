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

/// Prepare `v` to leave the innermost closing frame as an owned `+1` value
/// before `pop_frame(cg)` releases the rest of the frame, matching `epilogue`
/// and `leave_scope_preserving` ([GC-ARC-PERCEUS] [MEM-OWNERSHIP-STATIC]).
/// Detaches an unlent frame owner, takes a returned field, or else records a
/// second-owner check (refused under `--memory=ownership`) and retains under ARC.
pub(crate) fn detach_or_retain(cg: &mut Codegen, v: &crate::llty::Value) {
    if !super::managed(cg, v) {
        return;
    }
    let root = super::aliases::root(cg, &v.operand).to_owned();
    if let Some(entry) = super::take_entry(cg, &root) {
        cg.emit(format!("store i8* null, i8** {}", entry.slot));
        return;
    }
    if super::takes::take_returned(cg, &v.operand) {
        return;
    }
    super::second_owner_of(cg, v, None, super::Need::Returned);
    super::retain_val(cg, v);
}

/// Close the innermost region: drop every owner it still holds.
pub(crate) fn pop_frame(cg: &mut Codegen) {
    let _ = cg.arc.kinds.pop();
    if let Some(frame) = cg.arc.frames.pop() {
        release_entries(cg, &frame);
    }
}

/// Close an inlined function's `Scope` frame, transferring ownership of its
/// result value back to the caller's frame (matching `epilogue` return transfer).
pub(crate) fn leave_scope_preserving(
    cg: &mut Codegen,
    ret: Option<&crate::llty::Value>,
    jumped: bool,
) {
    if jumped {
        let _ = cg.arc.kinds.pop();
        drop(cg.arc.frames.pop());
        return;
    }
    let kept = ret.and_then(|v| preserve_from_top_frame(cg, v));
    pop_frame(cg);
    if let Some(entry) = kept
        && let Some(caller) = cg.arc.frames.last_mut()
    {
        caller.push(entry);
    }
}

fn preserve_from_top_frame(cg: &mut Codegen, v: &crate::llty::Value) -> Option<Entry> {
    if !super::managed(cg, v) {
        return None;
    }
    let root = super::aliases::root(cg, &v.operand).to_owned();
    if let Some(mut entry) = super::take_entry(cg, &root) {
        entry.name = None;
        entry.binding_scope = None;
        return Some(entry);
    }
    if super::takes::take_returned(cg, &v.operand) {
        super::own(cg, v);
        return cg.arc.frames.last_mut().and_then(Vec::pop);
    }
    super::second_owner_of(cg, v, None, super::Need::Returned);
    super::retain_val(cg, v);
    let ptr = super::as_i8ptr(cg, v);
    let slot = cg.hoist_arc_slot();
    cg.emit(format!("store i8* {ptr}, i8** {slot}"));
    Some(Entry {
        operand: v.operand.clone(),
        name: None,
        binding_scope: None,
        slot,
        pure_scalar: false,
        lent: false,
    })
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
        let slots: Vec<String> = cg.arc.frames.get(depth).map_or_else(Vec::new, |frame| {
            frame.iter().rev().map(|e| e.slot.clone()).collect()
        });
        release_exit_slots(cg, &slots);
    }
}

/// Release every hoisted spill slot in `start..end` (newest first), null-checked
/// and re-nulled. Used on local `try` fault exits to drop every allocation made
/// inside the `try` body regardless of inner block nesting [GC-ARC-PERCEUS].
pub(crate) fn release_slot_range(cg: &mut Codegen, start: usize, end: usize) {
    let slots: Vec<String> = (start..end)
        .rev()
        .map(|index| format!("%arc.s{index}"))
        .collect();
    release_exit_slots(cg, &slots);
}

/// Release a list of hoisted `i8**` slots (null-checked and re-nulled).
pub(crate) fn release_named_slots(cg: &mut Codegen, slots: &[String]) {
    release_exit_slots(cg, slots);
}

/// Runtime release hook symbol for `OspAbortCtx::drop_fn` (`None` under GC).
pub(crate) fn drop_fn_symbol(cg: &mut Codegen) -> Option<&'static str> {
    if super::is_gc_mode() {
        return None;
    }
    if cg.ownership.on {
        cg.add_extern(super::OWNERSHIP_FREE_DECL);
        Some("@osp_ownership_free")
    } else {
        cg.add_extern(super::RELEASE_DECL);
        Some("@osp_release")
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
