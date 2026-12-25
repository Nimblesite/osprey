//! Collections that code reaches by a way the scan does not follow
//! ([FLAVOR-DART-COLLECTION-ALIASES]). In `(box.any as Bag).items`, nothing says
//! whose `items` these are, so they may be those of any object that was put
//! where it is not followed.
use super::alias_heap::Heap;
use super::alias_things::{Obj, Objs, Part, Thing, Things};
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

impl Heap {
    /// Whether one of `some` may be one of `others` for all that is known: one
    /// was read from a field of an object nothing tells, and the other is held
    /// in that field of an object that may be there.
    pub(super) fn may_meet(&self, things: &Things, some: &Objs, others: &Objs) -> bool {
        let wild = [some, others].map(|objs| {
            let read = objs.iter().filter_map(|obj| things.read_from(*obj));
            let fields = read.filter(|read| things.is_wild(read.of));
            fields.map(|read| read.field).collect::<BTreeSet<_>>()
        });
        let [some_fields, other_fields] = &wild;
        !self.above(things, some).is_disjoint(others)
            || self.is_in_any(things, some, other_fields)
            || self.is_in_any(things, others, some_fields)
    }

    /// Whether one of `objs` is held in one of `fields`, by an object code
    /// elsewhere may have.
    fn is_in_any(&self, things: &Things, objs: &Objs, fields: &BTreeSet<&str>) -> bool {
        if fields.is_empty() {
            return false;
        }
        let mut read = objs.iter().filter_map(|obj| things.read_from(*obj));
        if read.any(|read| fields.contains(read.field)) {
            return true;
        }
        let above = self.above(things, objs);
        let mut cells = self.cells.iter();
        cells.any(|((of, part), held)| {
            matches!(part, Part::Field(field) if fields.contains(field.as_ref()))
                && held.keys().any(|obj| above.contains(obj))
                && self.is_put_away(things, *of)
        })
    }

    /// Whether `obj` was put where it is not followed, or something it is in.
    fn is_put_away(&self, things: &Things, obj: Obj) -> bool {
        let mut seen = Objs::from([obj]);
        let mut left = vec![obj];
        while let Some(obj) = left.pop() {
            if things.is_given(obj) || self.kept.contains(&obj) || self.escaped.contains(&obj) {
                return true;
            }
            for ((of, _), held) in &self.cells {
                if held.contains_key(&obj) && seen.insert(*of) {
                    left.push(*of);
                }
            }
        }
        false
    }
}
