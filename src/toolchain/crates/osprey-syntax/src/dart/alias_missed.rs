//! Who holds a collection and would not see a change to it
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Part, Thing};
use super::alias_told::{By, Cell, Place};
use super::alias_wording::Missed;
use std::collections::BTreeSet;

/// A change, and the things that hold what changes.
pub(super) struct Changed<'c> {
    pub(super) above: &'c Objs,
    pub(super) place: &'c Place,
    pub(super) by: By<'c>,
}

impl Scan<'_> {
    /// Who holds one of what is above the change and would not see it.
    pub(super) fn missed(&self, changed: &Changed<'_>, at: &Point) -> Option<Missed> {
        self.missed_by_name(changed, at)
            .or_else(|| self.missed_by_home(changed, at))
            .or_else(|| self.missed_by_field(changed, at))
            .or_else(|| self.is_untold(changed).then_some(Missed::Caller))
            .or_else(|| Self::is_repeated(changed, at).then_some(Missed::Twice))
    }

    fn missed_by_name(&self, changed: &Changed<'_>, at: &Point) -> Option<Missed> {
        let Changed { above, place, by } = changed;
        let sees = |cell: &Cell| *cell == place.cell || Some(cell) == self.rebinding.as_ref();
        let mut names = at.heap.names.iter().filter(|(name, held)| {
            !held.is_disjoint(above)
                && !sees(&Cell::Name((*name).clone()))
                && !self.is_read_from(name, &place.cell)
                && !self.stands_for.contains_key(*name)
        });
        let used =
            |name: &str| self.read_later_but(name, by.cache()) || self.called_later(name, at);
        let name = names.find(|(name, _)| used(name));
        name.map(|(name, _)| Missed::Name(name.clone()))
    }

    /// Whether the change goes through the field `field` of `of`, or that is
    /// about to get another value.
    fn field_sees(&self, place: &Place, of: Obj, field: &str) -> bool {
        let rebinding = self.rebinding.as_ref();
        place.cell.is_field(of, field) || rebinding.is_some_and(|cell| cell.is_field(of, field))
    }

    fn missed_by_home(&self, changed: &Changed<'_>, at: &Point) -> Option<Missed> {
        let is_there = |of: Obj| {
            let root = self.things.root_of(of);
            self.things.is_given(root) || root == of || self.is_alive(root, at)
        };
        let mut homes = at.heap.homes(&self.things, changed.above).into_iter();
        let home =
            homes.find(|(of, field)| !self.field_sees(changed.place, *of, field) && is_there(*of));
        home.map(|(_, field)| Missed::Field(field))
    }

    /// The first field, in the order of the cells.
    fn missed_by_field(&self, changed: &Changed<'_>, at: &Point) -> Option<Missed> {
        let above = changed.above.iter();
        let holders: BTreeSet<_> = above.flat_map(|obj| at.heap.cells.holders(*obj)).collect();
        holders.into_iter().find_map(|(of, part)| match part {
            Part::Field(field)
                if !self.field_sees(changed.place, *of, field) && self.is_alive(*of, at) =>
            {
                Some(Missed::Field(field.to_string()))
            }
            _ => None,
        })
    }

    /// Whether a caller holds it that cannot be told.
    fn is_untold(&self, changed: &Changed<'_>) -> bool {
        let told = |scope: usize| {
            let mut buildings = self.building.iter();
            buildings.any(|building| building.scope == scope && building.by_name)
        };
        let unsure = matches!(changed.by, By::Write { sure: false, .. });
        changed.above.iter().any(|obj| match self.things.get(*obj) {
            Thing::Param(scope, _) => unsure || !told(*scope),
            _ => false,
        })
    }

    /// Whether it is in a second place of what the change goes through.
    fn is_repeated(changed: &Changed<'_>, at: &Point) -> bool {
        let base = match &changed.place.cell {
            Cell::Name(name) => at.heap.names.get(name).cloned(),
            Cell::Field(of, field) => {
                let part = Part::field(field);
                let cells = &at.heap.cells;
                let held = of.iter().filter_map(|of| cells.get(&(*of, part.clone())));
                Some(held.flat_map(|held| held.keys().copied()).collect())
            }
            Cell::Nowhere => None,
        };
        base.is_some_and(|base| at.heap.repeats(&base, changed.above))
    }
}
