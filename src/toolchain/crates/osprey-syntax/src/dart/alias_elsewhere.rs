//! Collections that code reaches by a way the scan does not follow
//! ([FLAVOR-DART-COLLECTION-ALIASES]). In `(box.any as Bag).items`, nothing says
//! whose `items` these are, so they may be those of any object that was put
//! where it is not followed.
use super::alias_heap::Heap;
use super::alias_things::{Held, Obj, Objs, Part, Thing, Things};
use std::cell::OnceCell;
use std::collections::BTreeSet;

/// A collection, by the field it was read from.
struct Read<'t> {
    of: Obj,
    field: &'t str,
}

impl Things {
    /// The field `obj` was read from, or the collection it is an item of.
    fn read_from(&self, obj: Obj) -> Option<Read<'_>> {
        match self.get(obj) {
            Thing::Part(of, Part::Field(field)) => Some(Read { of: *of, field }),
            Thing::Part(of, _) => self.read_from(*of),
            _ => None,
        }
    }
}

/// What is known of some things, to ask which others they may meet.
pub(super) struct Meeting<'h> {
    heap: &'h Heap,
    things: &'h Things,
    /// Them, and what they are in.
    above: Objs,
    /// The fields they were read from, and those of an object nothing tells.
    read: BTreeSet<&'h str>,
    wild: BTreeSet<&'h str>,
    /// The fields that hold them in an object code elsewhere may have.
    homes: OnceCell<BTreeSet<&'h str>>,
    /// What such objects hold in the `wild` fields.
    there: OnceCell<Objs>,
}

impl Meeting<'_> {
    /// Whether one of the things may be one of `others` for all that is known:
    /// one was read from a field of an object nothing tells, and the other is
    /// held in that field of an object that may be there.
    pub(super) fn is_with(&self, others: &Objs) -> bool {
        !self.above.is_disjoint(others)
            || self.is_in_any(&self.things.wild_fields(others))
            || self.has_any(others)
    }

    /// Whether one of the things may be held in one of `fields`.
    fn is_in_any(&self, fields: &BTreeSet<&str>) -> bool {
        let homes = || {
            let held = |held: &Held| held.keys().any(|obj| self.above.contains(*obj));
            let homes = self.heap.put_away(self.things, |_, cell| held(cell));
            homes.map(|(field, _)| field).collect()
        };
        !fields.is_empty()
            && (!self.read.is_disjoint(fields)
                || !self.homes.get_or_init(homes).is_disjoint(fields))
    }

    /// Whether one of `others` may be held in one of the `wild` fields.
    fn has_any(&self, others: &Objs) -> bool {
        if self.wild.is_empty() {
            return false;
        }
        let there = || {
            let is_wild = |field: &str, _: &Held| self.wild.contains(field);
            let there = self.heap.put_away(self.things, is_wild);
            there.flat_map(|(_, held)| held.keys().copied()).collect()
        };
        let there = self.there.get_or_init(there);
        let above = || self.heap.cells.above(self.things, others);
        !self.things.fields(others).is_disjoint(&self.wild)
            || (!there.is_empty() && !above().is_disjoint(there))
    }
}

impl Things {
    /// The fields `objs` were read from.
    fn fields(&self, objs: &Objs) -> BTreeSet<&str> {
        let read = objs.iter().filter_map(|obj| self.read_from(*obj));
        read.map(|read| read.field).collect()
    }

    /// Those of them that are fields of an object nothing tells.
    fn wild_fields(&self, objs: &Objs) -> BTreeSet<&str> {
        let read = objs.iter().filter_map(|obj| self.read_from(*obj));
        let wild = read.filter(|read| self.is_wild(read.of));
        wild.map(|read| read.field).collect()
    }
}

impl Heap {
    /// Tells what `some` may meet.
    pub(super) fn meeting<'h>(&'h self, things: &'h Things, some: &Objs) -> Meeting<'h> {
        Meeting {
            heap: self,
            things,
            above: self.cells.above(things, some),
            read: things.fields(some),
            wild: things.wild_fields(some),
            homes: OnceCell::new(),
            there: OnceCell::new(),
        }
    }

    /// The fields that are `asked` for of objects that were put where they are
    /// not followed, or into something that was, with what they hold.
    fn put_away<'h>(
        &'h self,
        things: &'h Things,
        asked: impl Fn(&str, &Held) -> bool,
    ) -> impl Iterator<Item = (&'h str, &'h Held)> {
        self.cells.iter().filter_map(move |((of, part), held)| {
            let Part::Field(field) = part else {
                return None;
            };
            let is_away = |of| {
                let cells = &self.cells;
                cells.leads_out(of, |obj| self.outlives(things, obj))
            };
            (asked(field, held) && is_away(*of)).then_some((field.as_ref(), held.as_ref()))
        })
    }

    /// Whether whoever has the function's things may have `obj` once it is over.
    pub(super) fn outlives(&self, things: &Things, obj: Obj) -> bool {
        things.is_given(obj) || self.kept.contains(obj) || self.escaped.contains(obj)
    }
}
