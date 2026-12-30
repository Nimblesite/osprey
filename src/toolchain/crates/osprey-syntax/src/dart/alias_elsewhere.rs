//! Collections that code reaches by a way the scan does not follow
//! ([FLAVOR-DART-COLLECTION-ALIASES]). In `(box.any as Bag).items`, nothing says
//! whose `items` these are, so they may be those of any object that was put
//! where it is not followed.
use super::alias_heap::Heap;
use super::alias_things::{Obj, Objs, Part, Things};
use osprey_ast::fast_hash::{FastMap, FastSet};
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

/// What objects hold in their fields that were put where they are not followed,
/// or into something that was: by interned field ID, once asked for.
#[derive(Default)]
pub(super) struct Away(RefCell<FastMap<u32, Rc<Objs>>>);

/// What is known of some things, to ask which others they may meet.
pub(super) struct Meeting<'h> {
    heap: &'h Heap,
    things: &'h Things,
    /// The original things, for lazy computation of `read`.
    some: Objs,
    /// Them, and what they are in.
    above: Objs,
    /// Interned field IDs they were read from, and those of an object nothing tells.
    read: OnceCell<FastSet<u32>>,
    wild: FastSet<u32>,
    /// Interned field IDs that hold them in an object code elsewhere may have.
    homes: OnceCell<FastSet<u32>>,
    away: &'h Away,
}

impl Meeting<'_> {
    /// Whether one of the things may be one of `others` for all that is known:
    /// one was read from a field of an object nothing tells, and the other is
    /// held in that field of an object that may be there.
    pub(super) fn is_with(&self, others: &Objs) -> bool {
        !self.above.is_disjoint(others) || self.is_in_wild_of(others) || self.has_any(others)
    }

    /// Whether one of `self`'s things may be held in a wild field of `others`.
    fn is_in_wild_of(&self, others: &Objs) -> bool {
        let mut wild = others
            .iter()
            .filter_map(|obj| self.things.wild_field_id(*obj));
        let Some(first) = wild.next() else {
            return false;
        };
        let read = self.read.get_or_init(|| self.things.field_ids(&self.some));
        if read.contains(&first) || wild.clone().any(|id| read.contains(&id)) {
            return true;
        }
        let homes = self.homes.get_or_init(|| self.away_homes());
        homes.contains(&first) || wild.any(|id| homes.contains(&id))
    }

    fn away_homes(&self) -> FastSet<u32> {
        let cells = &self.heap.cells;
        let holders = self.above.iter().flat_map(|obj| cells.holders(*obj));
        holders
            .filter_map(|(of, part)| match part {
                Part::Field(field) if self.heap.is_away(self.things, *of) => {
                    self.things.field_id_of(field)
                }
                _ => None,
            })
            .collect()
    }

    /// Whether one of `others` may be held in one of the `wild` fields.
    fn has_any(&self, others: &Objs) -> bool {
        if self.wild.is_empty() {
            return false;
        }
        if others
            .iter()
            .filter_map(|obj| self.things.read_field_id(*obj))
            .any(|id| self.wild.contains(&id))
        {
            return true;
        }
        let above = OnceCell::new();
        let above = || above.get_or_init(|| self.heap.cells.above(self.things, others));
        self.wild.iter().any(|&field_id| {
            let there = self.away.held_in(self.things, self.heap, field_id);
            !there.is_empty() && !above().is_disjoint(&there)
        })
    }
}

impl Away {
    /// What objects that code elsewhere may have hold in `field_id`.
    fn held_in(&self, things: &Things, heap: &Heap, field_id: u32) -> Rc<Objs> {
        if let Some(known) = self.0.borrow().get(&field_id) {
            return Rc::clone(known);
        }
        let Some(field) = things.field_name(field_id) else {
            return Rc::default();
        };
        let cells = heap.cells.iter().filter(|((of, part), _)| {
            matches!(part, Part::Field(own) if **own == *field) && heap.is_away(things, *of)
        });
        let held = Rc::new(cells.flat_map(|(_, held)| held.keys().copied()).collect());
        let _none = self.0.borrow_mut().insert(field_id, Rc::clone(&held));
        held
    }
}

impl Things {
    fn field_ids(&self, objs: &Objs) -> FastSet<u32> {
        objs.iter()
            .filter_map(|obj| self.read_field_id(*obj))
            .collect()
    }

    fn wild_field_ids(&self, objs: &Objs) -> FastSet<u32> {
        objs.iter()
            .filter_map(|obj| self.wild_field_id(*obj))
            .collect()
    }

    /// The fields `objs` were read from.
    pub(super) fn fields(&self, objs: &Objs) -> BTreeSet<&str> {
        objs.iter()
            .filter_map(|obj| self.read_field_id(*obj))
            .filter_map(|id| self.field_name(id))
            .collect()
    }

    /// Those of them that are fields of an object nothing tells.
    pub(super) fn wild_fields(&self, objs: &Objs) -> BTreeSet<&str> {
        objs.iter()
            .filter_map(|obj| self.wild_field_id(*obj))
            .filter_map(|id| self.field_name(id))
            .collect()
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
            some: some.clone(),
            above: self.cells.above(things, some),
            read: OnceCell::new(),
            wild: things.wild_field_ids(some),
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
