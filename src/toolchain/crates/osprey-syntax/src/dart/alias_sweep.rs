//! What a finished part of a function leaves behind that no code can come to
//! any more ([FLAVOR-DART-COLLECTION-ALIASES]). A long test file makes
//! thousands of things, and each test comes to its own only.
use super::alias_apart::Writes;
use super::alias_heap::Heap;
use super::alias_near::Near;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Thing};
use osprey_ast::fast_hash::FastSet;
use std::collections::BTreeSet;

/// How few things in fields and collections are not worth a look.
const FEW: usize = 64;

impl Scan<'_> {
    /// Leaves out what no code can come to after a statement of the function's
    /// own block, once there is twice as much as the last time. Within a
    /// statement, what was evaluated so far may be in no name.
    pub(super) fn sweep_after_statement(&mut self, ways: &mut [Point]) {
        if self.frames.len() != 1 || self.replays.is_running() {
            return;
        }
        let count = |ways: &[Point]| ways.iter().map(|at| at.heap.cells.len()).sum::<usize>();
        if count(ways) > self.replays.swept.saturating_mul(2).max(FEW) {
            for at in &mut *ways {
                at.heap = self.swept(&at.heap, &BTreeSet::new(), &Objs::new());
            }
            self.replays.swept = count(ways);
        }
    }

    /// `heap` without what code can't come to from its names, from `more`, or
    /// by one of the literals at `sites` or that code elsewhere has. What holds
    /// a thing that is left stays, since a change of that may be refused for it.
    pub(super) fn swept(&self, heap: &Heap, sites: &BTreeSet<usize>, more: &Objs) -> Heap {
        let sites: Vec<usize> = sites.iter().copied().collect();
        let running = self.running(&sites, heap);
        let near = Near::of(heap, &self.things, &running);
        let named = heap.names.values().flatten().chain(more);
        let mut roots: FastSet<Obj> = named.map(|obj| self.things.root_of(*obj)).collect();
        roots.extend(self.not_made(heap));
        for site in &running {
            roots.extend(self.writes_summed(*site, &near).things);
        }
        roots.extend(self.known_changed());
        let reach = self.reach_all(&near, &running, roots);
        let written = reach.within.union(&near.common).copied().collect();
        near.part(&self.things, &reach, &written, &running)
    }

    /// What literals were found to change.
    fn known_changed(&self) -> FastSet<Obj> {
        let mut writes = Writes::default();
        for event in self.replays.events() {
            self.wrote_in(&mut writes, event, &FastSet::default());
        }
        writes.things
    }

    /// What `heap` holds that the function did not make, by what it is a part
    /// of.
    fn not_made(&self, heap: &Heap) -> FastSet<Obj> {
        let held = heap.cells.values().flat_map(|held| held.keys());
        let held = held.chain(heap.kept.iter()).chain(heap.many.iter());
        let roots = held.map(|obj| self.things.root_of(*obj));
        let roots = roots.filter(|root| !matches!(self.things.get(*root), Thing::Made(_)));
        roots.collect()
    }
}
