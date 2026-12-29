//! Collections that code reaches by a way the scan does not follow
//! ([FLAVOR-DART-COLLECTION-ALIASES]). In `(box.any as Bag).items`, nothing says
//! whose `items` these are, so they may be those of any object that was put
//! where it is not followed.
use super::alias_heap::Heap;
use super::alias_things::{Obj, Objs, Part, Thing, Things};
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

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

/// What objects hold in their fields that were put where they are not followed,
/// or into something that was: by the fields, once they were asked for.
#[derive(Default)]
pub(super) struct Away(RefCell<BTreeMap<String, Rc<Objs>>>);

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
    away: &'h Away,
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
            let cells = &self.heap.cells;
            let holders = self.above.iter().flat_map(|obj| cells.holders(*obj));
            let homes = holders.filter_map(|(of, part)| match part {
                Part::Field(field) if self.heap.is_away(self.things, *of) => Some(&**field),
                _ => None,
            });
            homes.collect()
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
        let above = OnceCell::new();
        let above = || above.get_or_init(|| self.heap.cells.above(self.things, others));
        let is_there = |field: &&str| {
            let there = self.away.held_in(self.things, self.heap, field);
            !there.is_empty() && !above().is_disjoint(&there)
        };
        !self.things.fields(others).is_disjoint(&self.wild) || self.wild.iter().any(is_there)
    }
}

impl Away {
    /// What objects that code elsewhere may have hold in `field`.
    fn held_in(&self, things: &Things, heap: &Heap, field: &str) -> Rc<Objs> {
        if let Some(known) = self.0.borrow().get(field) {
            return Rc::clone(known);
        }
        let cells = heap.cells.iter().filter(|((of, part), _)| {
            matches!(part, Part::Field(own) if **own == *field) && heap.is_away(things, *of)
        });
        let held = Rc::new(cells.flat_map(|(_, held)| held.keys().copied()).collect());
        let mut known = self.0.borrow_mut();
        let _none = known.insert(field.to_owned(), Rc::clone(&held));
        held
    }
}

impl Things {
    /// The fields `objs` were read from.
    pub(super) fn fields(&self, objs: &Objs) -> BTreeSet<&str> {
        let read = objs.iter().filter_map(|obj| self.read_from(*obj));
        read.map(|read| read.field).collect()
    }

    /// Those of them that are fields of an object nothing tells.
    pub(super) fn wild_fields(&self, objs: &Objs) -> BTreeSet<&str> {
        let read = objs.iter().filter_map(|obj| self.read_from(*obj));
        let wild = read.filter(|read| self.is_wild(read.of));
        wild.map(|read| read.field).collect()
    }
}

impl Heap {
    /// Tells what `some` may meet, where `away` was asked of this heap only.
    pub(super) fn meeting<'h>(
        &'h self,
        things: &'h Things,
        away: &'h Away,
        some: &Objs,
    ) -> Meeting<'h> {
        Meeting {
            heap: self,
            things,
            above: self.cells.above(things, some),
            read: things.fields(some),
            wild: things.wild_fields(some),
            homes: OnceCell::new(),
            away,
        }
    }

    /// Whether `obj` was put where it is not followed, or into something that
    /// was.
    fn is_away(&self, things: &Things, obj: Obj) -> bool {
        self.cells.leads_out(obj, |obj| self.outlives(things, obj))
    }

    /// Whether whoever has the function's things may have `obj` once it is over.
    pub(super) fn outlives(&self, things: &Things, obj: Obj) -> bool {
        things.is_given(obj) || self.escaped.contains(obj) || self.is_kept(things, obj)
    }

    /// Whether `obj`, or what it is a part of that nothing was put in, is in a
    /// field that is not followed.
    fn is_kept(&self, things: &Things, obj: Obj) -> bool {
        self.kept.contains(obj)
            || things
                .unseen_part_of(obj)
                .is_some_and(|of| self.is_kept(things, of))
    }

    /// Notes that `more` are in a field that is not followed. That goes without
    /// saying for the parts of one that is.
    pub(super) fn keep(&mut self, things: &Things, more: &Objs) {
        let mut parts = Vec::new();
        for obj in more {
            if things.unseen_part_of(*obj).is_some() {
                parts.push(*obj);
            } else if !self.kept.contains(*obj) {
                let _new = Rc::make_mut(&mut self.kept).insert(*obj);
            }
        }
        for obj in parts {
            if !self.is_kept(things, obj) {
                let _new = Rc::make_mut(&mut self.kept).insert(obj);
            }
        }
    }
}
