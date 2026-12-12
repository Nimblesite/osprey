//! Ownership transferred into constructor fields.
use super::{conditional_floor, Codegen};
use crate::llty::Value;

/// Transfer a locally owned managed value into an `OspAbortCtx` payload slot
/// without retaining (single-move ownership), or retain a borrowed value.
/// Returns `true` iff the payload is a managed pointer requiring `drop_fn`.
pub(crate) fn move_to_abort(cg: &mut Codegen, value: &Value) -> bool {
    if !super::managed(cg, value) {
        return false;
    }
    let operand = super::aliases::root(cg, &value.operand).to_owned();
    let slot = cg
        .arc
        .frames
        .iter()
        .rev()
        .flat_map(|frame| frame.iter().rev())
        .find(|e| e.operand == operand && !e.lent)
        .map(|e| e.slot.clone());
    if let Some(slot) = slot {
        cg.emit(format!("store i8* null, i8** {slot}"));
    } else {
        super::escape_retain(cg, value);
    }
    true
}

/// Hand one reference to a container. Borrowed elements need their own hold;
/// an unnamed owner in the current iteration can transfer its existing one.
pub(crate) fn transfer_or_retain(cg: &mut Codegen, value: &Value) {
    if value.ty.is_managed_ptr() && !consume_into_store(cg, &value.operand) {
        super::escape_retain(cg, value);
    }
}

/// Hand one reference to a loop accumulator slot at iteration end: any owner
/// still in the closing iteration frame moves before the frame drops; anything
/// from an outer scope is retained [GC-ARC-PERCEUS].
pub(crate) fn transfer_iteration_or_retain(cg: &mut Codegen, value: &Value) {
    if !value.ty.is_managed_ptr() || consume_into_store(cg, &value.operand) {
        return;
    }
    if !take_current_frame_owner(cg, &value.operand) {
        super::escape_retain(cg, value);
    }
}

fn take_current_frame_owner(cg: &mut Codegen, operand: &str) -> bool {
    let operand = super::aliases::root(cg, operand).to_owned();
    let Some(frame) = cg.arc.frames.last_mut() else {
        return false;
    };
    let Some(at) = frame.iter().rposition(|e| e.operand == operand && !e.lent) else {
        return false;
    };
    let slot = frame.remove(at).slot;
    cg.emit(format!("store i8* null, i8** {slot}"));
    true
}

/// Transfer an iteration-owned value into a self-TCO back-edge slot without
/// mutating the ledger (sibling match arms keep their entries), avoiding a
/// redundant `osp_retain` + `osp_release` pair right before `release_frames_from`.
pub(crate) fn transfer_loop_owner_or_retain(
    cg: &mut Codegen,
    value: &Value,
    loop_frame_depth: usize,
    moved_slots: &mut std::collections::HashSet<String>,
) {
    if !value.ty.is_managed_ptr() || consume_into_store(cg, &value.operand) {
        return;
    }
    let operand = super::aliases::root(cg, &value.operand).to_owned();
    let slot = cg
        .arc
        .frames
        .get(loop_frame_depth..)
        .into_iter()
        .flatten()
        .rev()
        .flat_map(|frame| frame.iter().rev())
        .find(|e| e.operand == operand && !e.lent && !moved_slots.contains(&e.slot))
        .map(|e| e.slot.clone());
    if let Some(slot) = slot {
        let _ = moved_slots.insert(slot.clone());
        cg.emit(format!("store i8* null, i8** {slot}"));
    } else {
        super::escape_retain(cg, value);
    }
}

/// The file-scope binding `name` hands its module global the reference it
/// holds on `operand`: the one the binding owns, or a fresh copy made to store.
/// False when the ledger holds neither, and the global must count its own.
pub(crate) fn give_binding(cg: &mut Codegen, name: &str, operand: &str) -> bool {
    let operand = super::aliases::root(cg, operand).to_owned();
    let Some(frame) = cg.arc.frames.last_mut() else {
        return false;
    };
    let held = frame.iter().rposition(|e| {
        e.operand == operand && !e.lent && e.name.as_deref().is_none_or(|bound| bound == name)
    });
    let Some(at) = held else {
        return false;
    };
    let slot = frame.remove(at).slot;
    cg.emit(format!("store i8* null, i8** {slot}"));
    true
}

/// Perceus "move into constructor" (TR §2.3, the *own* argument rule): a store
/// into a heap slot normally dups, because the owning block's drop mask will
/// release that slot at the object's death. But when the stored pointer is a
/// freshly-produced owner the current region still holds, the store can MOVE it
/// instead — the +1 the region was about to drop at its end becomes the field's
/// reference. No dup, no region-end release: `store_field` calls this before
/// falling back to [`super::dup_store`], turning `retain(x); store x, field; …;
/// release(x)` into a single `store x, field` on every constructor argument.
///
/// The safety gate is *unnamed entry of the innermost frame* — the exact rc == 1
/// shape [`super::consume_fresh`] proves. `let`-bound owners are *named* and a value
/// that might be read again is therefore never moved out from under its later
/// uses; cell-backed `mut` owners ([`super::own_beyond_stmt`]) and every parent-region
/// owner live in an outer frame and are likewise excluded. A borrow (parameter,
/// field load, phi) was never registered, so it is not found and the caller
/// dups it as before. Returns true when it consumed an owner.
/// Store `operand` into a heap slot spelled `slot_ty` whose block releases it at
/// its death: a fresh owner moves in, anything else gains a reference
/// [GC-ARC-PERCEUS].
pub(crate) fn store_owned(cg: &mut Codegen, slot_ty: &str, operand: &str) {
    let moved =
        slot_ty.ends_with('*') && operand.starts_with('%') && consume_into_store(cg, operand);
    if !moved {
        super::dup_store(cg, slot_ty, operand);
    }
}

pub(crate) fn consume_into_store(cg: &mut Codegen, operand: &str) -> bool {
    match take_owner(cg, operand) {
        Some(slot) => {
            cg.emit(format!("store i8* null, i8** {slot}"));
            true
        }
        None => super::takes::take_field(cg, operand),
    }
}

fn take_owner(cg: &mut Codegen, operand: &str) -> Option<String> {
    let floor = conditional_floor(cg);
    let operand = &super::aliases::root(cg, operand).to_owned();
    let fresh = cg.arc.frames.last_mut().and_then(|frame| {
        frame
            .iter()
            .rposition(|e| e.operand == *operand && e.name.is_none() && !e.lent)
            .filter(|at| *at >= floor)
            .map(|at| frame.remove(at).slot)
    });
    // Else a binding at its last use gives up the reference it holds.
    fresh.or_else(|| super::moves::give_up(cg, operand))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arc::{frame_mark, open_conditional, own};
    use crate::llty::{LType, Value};

    #[test]
    fn a_branch_cannot_consume_an_owner_needed_by_its_sibling() {
        let mut cg = Codegen::new();
        cg.begin_function("conditional_constructor", None);
        let owner = Value::new("%before_branch", LType::Ptr);
        own(&mut cg, &owner);
        let mark = frame_mark(&cg);
        open_conditional(&mut cg, mark);
        assert!(!consume_into_store(&mut cg, &owner.operand));
        assert_eq!(frame_mark(&cg), mark);
    }

    #[test]
    fn a_constructor_can_consume_an_owner_created_inside_its_branch() {
        let mut cg = Codegen::new();
        cg.begin_function("branch_local_constructor", None);
        open_conditional(&mut cg, 0);
        let owner = Value::new("%in_branch", LType::Ptr);
        own(&mut cg, &owner);
        assert!(consume_into_store(&mut cg, &owner.operand));
        assert_eq!(frame_mark(&cg), 0);
    }

    fn temporary_constructor_module() -> crate::error::Result<String> {
        let source = "type Box<T> = { items: List<T> }\n\
            fn choose(items, ok) = if ok { Box { items: items } } else { Box { items: [] } }\n\
            let answer = choose(listAppend([], 1), false)\n";
        let parsed = osprey_syntax::parse_program(source);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        crate::compile_program(&parsed.program)
    }

    fn appended_operand(ir: &str) -> Option<&str> {
        ir.lines()
            .find(|line| {
                line.contains(" = call i8* @osprey_list_append_of")
                    || line.contains(" = call i8* @osprey_list_append_take")
            })
            .and_then(|line| line.split_whitespace().next())
    }

    #[test]
    fn matching_cannot_move_a_temporary_only_on_the_success_path() {
        let emitted = temporary_constructor_module();
        assert!(emitted.is_ok(), "{emitted:?}");
        let Ok(ir) = emitted else { return };
        let allocation = appended_operand(&ir);
        assert!(allocation.is_some(), "missing temporary list: {ir}");
        let Some(operand) = allocation else {
            return;
        };
        assert!(
            ir.contains(&format!("@osp_retain(i8* {operand})")),
            "a conditional store must retain the outer owner: {ir}"
        );
    }
}
