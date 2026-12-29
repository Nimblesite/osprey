//! Owner slots that a closed region emptied, for the next owner to take
//! [GC-ARC-PERCEUS]. Every edge out of the function names every slot it has, so
//! a slot of its own for each temporary would make that code, and the time LLVM
//! takes over it, grow with the square of the number of statements (#936).
use super::{Codegen, Entry};
use std::ops::Range;

/// The slots nothing owns wherever the lowering is: null on every run.
#[derive(Clone, Default)]
pub(super) struct Spares {
    free: Vec<usize>,
    /// Slots that a fault exit releases after the code that filled them: what
    /// is stored there before that exit ran would be freed by it.
    sealed: Vec<Range<usize>>,
}

impl Spares {
    fn add(&mut self, index: usize) {
        if !self.free.contains(&index) && !self.sealed.iter().any(|range| range.contains(&index)) {
            self.free.push(index);
        }
    }

    /// The newest spare slot an exit that releases from `first` up covers.
    fn take(&mut self, first: usize) -> Option<usize> {
        let at = self.free.iter().rposition(|index| *index >= first)?;
        Some(self.free.remove(at))
    }

    fn seal(&mut self, range: &Range<usize>) {
        self.free.retain(|index| !range.contains(index));
        self.sealed.push(range.clone());
    }
}

/// `entries` were released where the lowering is: their slots are spare.
pub(super) fn give_back(cg: &mut Codegen, entries: &[Entry]) {
    for entry in entries.iter().rev() {
        cg.arc.spares.add(entry.index);
    }
}

/// A slot for a new owner: a spare one, or else one more in the frame.
pub(super) fn slot_for_owner(cg: &mut Codegen) -> usize {
    let landing = crate::effects::first_slot_of_landing(cg);
    let first = crate::effects::first_slot_of_try(cg).max(landing);
    cg.arc.spares.take(first).unwrap_or_else(|| {
        let index = cg.arc_slot_count;
        drop(cg.hoist_arc_slot());
        index
    })
}

/// The slots from `first` up, which an exit that is emitted later releases: no
/// owner made before it may take one of them.
pub(crate) fn seal_slots(cg: &mut Codegen, first: usize) -> Range<usize> {
    let slots = first..cg.arc_slot_count;
    cg.arc.spares.seal(&slots);
    slots
}
