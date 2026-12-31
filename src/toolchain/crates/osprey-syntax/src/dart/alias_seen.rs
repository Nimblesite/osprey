//! What working out a call looks at ([FLAVOR-DART-COLLECTION-ALIASES]). A call
//! made again does the same as before when all of that is still the same,
//! whatever else is held differently by then.
use super::alias_cells::{Cells, Key};
use super::alias_imports::Known;
use super::alias_things::{Held, Obj, Objs};
use osprey_ast::fast_hash::FastSet;
use std::rc::Rc;

/// What is known of things at a call.
#[derive(Default)]
pub(super) struct Looked {
    pub(super) known: Known,
    /// The things whose parts were looked at to know it.
    pub(super) at: FastSet<Obj>,
}

/// Things, and what their parts held.
#[derive(Default)]
pub(super) struct Seen {
    owners: Objs,
    cells: Vec<(Key, Rc<Held>)>,
}

impl Seen {
    pub(super) fn of(looked: &Looked, cells: &Cells) -> Self {
        let mut seen = Self::default();
        seen.add(looked, cells);
        seen
    }

    /// Adds what `looked` was found in.
    pub(super) fn add(&mut self, looked: &Looked, cells: &Cells) {
        self.owners.extend(&looked.at);
        let held = cells.of_all(&self.owners);
        let held = held.map(|(key, held)| (key.clone(), Rc::clone(held)));
        self.cells = held.collect();
    }

    /// Whether the parts hold the same in `cells`.
    pub(super) fn is_in(&self, cells: &Cells) -> bool {
        let known = self.cells.iter().map(|(key, held)| (key, held));
        cells.of_all(&self.owners).eq(known)
    }
}
