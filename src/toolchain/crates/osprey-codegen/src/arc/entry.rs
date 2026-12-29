//! One owner in the ARC ledger [GC-ARC-PERCEUS].
use super::paths::{Gift, Path, Paths};
use super::{ArcLedger, Codegen};
use crate::llty::Value;

/// One owned value: the SSA operand it was registered under (for move
/// detection at `bind`), the binding name once `let`-bound (for last-use
/// drops, M6), the entry-block spill slot holding it, and whether the block
/// provably holds no managed references (a scalar-payload Result with no
/// heap errmsg — eligible for [`super::consume_fresh`]).
#[derive(Clone)]
pub(super) struct Entry {
    pub(super) operand: String,
    pub(super) name: Option<String>,
    /// Unique lexical scope that introduced `name`; absent for temporaries.
    pub(super) binding_scope: Option<usize>,
    pub(super) slot: String,
    pub(super) pure_scalar: bool,
    /// A closure cell holding borrowed captures [MEM-OWNERSHIP-STATIC-CLOSURES]:
    /// it dies with its statement, so no binding, store or return takes it.
    pub(super) lent: bool,
    /// The number of `slot`: how many the function had before it.
    pub(super) index: usize,
    /// The path that fills `slot`; on any other the slot is null.
    made: Option<Path>,
    /// Where the reference in `slot` was given away, which leaves it null.
    given: Vec<Gift>,
}

impl Entry {
    /// An unnamed owner of the reference `value` carries, in a slot the path
    /// being lowered fills.
    pub(super) fn fill(cg: &mut Codegen, value: &Value) -> Entry {
        let pointer = super::as_i8ptr(cg, value);
        let index = super::spares::slot_for_owner(cg);
        let slot = format!("%arc.s{index}");
        cg.emit(format!("store i8* {pointer}, i8** {slot}"));
        Entry {
            operand: value.operand.clone(),
            name: None,
            binding_scope: None,
            slot,
            pure_scalar: false,
            lent: false,
            index,
            made: cg.arc.paths.here(),
            given: Vec::new(),
        }
    }

    /// The same owner, bound to `name` in the current lexical scope.
    pub(super) fn named(mut self, cg: &Codegen, name: &str) -> Entry {
        self.name = Some(name.to_owned());
        self.binding_scope = cg.scope_id();
        self
    }

    /// Whether this owner can give `operand` away on the path being lowered:
    /// its slot holds the reference on every run that gets here.
    pub(super) fn gives(&self, paths: &Paths, operand: &str) -> bool {
        self.operand == operand
            && !self.lent
            && paths.reaches(self.made)
            && !self.given.iter().any(|gift| gift.reaches(paths))
    }

    /// Give the reference away on the path being lowered, which `ends` there or
    /// goes on: the slot to clear. The owner stays for the other paths.
    pub(super) fn give(&mut self, paths: &Paths, ends: bool) -> String {
        self.given.push(Gift::here(paths, ends));
        self.slot.clone()
    }
}

/// The path being lowered ends by handing `operand` on: the newest owner of it
/// in the frames from `depth` up whose slot is at least the `first`th gives its
/// reference. False when none can.
pub(super) fn give_and_end(cg: &mut Codegen, operand: &str, depth: usize, first: usize) -> bool {
    let ArcLedger { frames, paths, .. } = &mut cg.arc;
    let inner = frames.iter_mut().skip(depth).flatten().rev();
    let mut held = inner.filter(|e| e.index >= first && e.gives(paths, operand));
    let Some(slot) = held.next().map(|entry| entry.give(paths, true)) else {
        return false;
    };
    clear(cg, &slot);
    true
}

/// The reference `slot` held has moved: nothing frees it through `slot` now.
pub(super) fn clear(cg: &mut Codegen, slot: &str) {
    cg.emit(format!("store i8* null, i8** {slot}"));
}

/// Remove an entry from the innermost frame and null its spill slot so closing
/// that frame does not release a value transferring into an outer join phi.
pub(crate) fn detach_entry(cg: &mut Codegen, operand: &str) {
    let _ = detach(cg, operand);
}

/// [`detach_entry`], answering whether the frame owned `operand`.
pub(super) fn detach(cg: &mut Codegen, operand: &str) -> bool {
    let entry = take_entry(cg, operand);
    if let Some(entry) = &entry {
        clear(cg, &entry.slot);
    }
    entry.is_some()
}

/// Remove and return the innermost-frame entry registered under `operand`.
pub(super) fn take_entry(cg: &mut Codegen, operand: &str) -> Option<Entry> {
    let ArcLedger { frames, paths, .. } = &mut cg.arc;
    let frame = frames.last_mut()?;
    let at = frame.iter().rposition(|e| e.gives(paths, operand))?;
    Some(frame.remove(at))
}
