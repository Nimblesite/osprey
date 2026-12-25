//! The fields that share a collection from the end of a Dart function on
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_given::plain;
use super::alias_heap::Heap;
use super::alias_members::Member;
use super::alias_scan::Scan;
use super::alias_things::{Obj, Objs, Part, Thing, Things, DEEPEST};
use super::collection_aliases::note;
use std::collections::{BTreeMap, BTreeSet};

/// A field of a thing.
type Field = (Obj, String);

/// What holds each thing of a heap.
#[derive(Default)]
struct Holders<'h> {
    /// The collections it is an item of, and the like.
    around: BTreeMap<Obj, Vec<Obj>>,
    fields: BTreeMap<Obj, Vec<(Obj, &'h str)>>,
}

impl<'h> Holders<'h> {
    fn of(heap: &'h Heap) -> Self {
        let mut holders = Self::default();
        for ((of, part), held) in &heap.cells {
            for obj in held.keys() {
                match part {
                    Part::Field(name) => {
                        let fields = holders.fields.entry(*obj).or_default();
                        fields.push((*of, name.as_ref()));
                    }
                    Part::Item | Part::Source | Part::Captured => {
                        holders.around.entry(*obj).or_default().push(*of);
                    }
                    Part::Answer => {}
                }
            }
        }
        holders
    }

    /// The fields that hold one of `goals`, or a collection it is in.
    fn fields(&self, heap: &Heap, things: &Things, goals: &Objs) -> BTreeSet<Field> {
        let above = heap.above_by(things, goals, |obj| {
            self.around.get(&obj).cloned().unwrap_or_default()
        });
        let mut fields = heap.homes(things, &above);
        let held = above.iter().filter_map(|obj| self.fields.get(obj));
        fields.extend(held.flatten().map(|(of, name)| (*of, (*name).to_owned())));
        fields
    }
}

impl Scan<'_> {
    /// Refuses a field that shares a collection with another from now on, when
    /// the program changes that collection in place through one of them.
    pub(super) fn refuse_shared(&mut self, heap: &Heap) {
        let holders = Holders::of(heap);
        let mut fields: BTreeSet<Field> = self.stored.keys().cloned().collect();
        for (of, part) in heap.cells.keys() {
            if let Part::Field(name) = part {
                let _new = fields.insert((*of, name.to_string()));
            }
        }
        let homes = heap.homes(&self.things, &heap.held_things());
        fields.extend(homes);
        for changed in fields {
            let goals = self.changed_through(heap, &changed);
            if goals.is_empty() {
                continue;
            }
            let sharing = holders.fields(heap, &self.things, &goals);
            for missing in sharing.iter().filter(|field| **field != changed) {
                let message = shared_refusal(plain(&changed.1), plain(&missing.1));
                let stored = [&changed, missing].map(|field| self.stored.get(field).copied());
                for pos in stored.into_iter().flatten() {
                    if let Some(refused) = self.refusals() {
                        note(&mut refused.always, message.clone(), pos);
                    }
                }
            }
        }
    }

    /// The collections the program changes in place through a field: the one it
    /// holds, or the items of that.
    fn changed_through(&mut self, heap: &Heap, (of, field): &Field) -> Objs {
        let grown = [false, true].map(|inside| self.is_grown(*of, field, inside));
        if grown == [false, false] {
            return Objs::new();
        }
        let part = Part::field(field);
        let held = heap.read(&mut self.things, &Objs::from([*of]), &part);
        let mut changed = if grown == [false, true] {
            Objs::new()
        } else {
            held.clone()
        };
        if grown != [true, false] {
            let mut items = held;
            for _ in 0..DEEPEST {
                items = heap.read(&mut self.things, &items, &Part::Item);
                changed.extend(&items);
            }
        }
        changed
    }

    /// Whether the program changes in place what the field `field` of `of`
    /// holds, or an item `inside` that.
    fn is_grown(&self, of: Obj, field: &str, inside: bool) -> bool {
        let mut grown = self.grown.iter();
        let class = match self.things.get(of) {
            Thing::World => {
                return grown.any(|(_, name, items)| name == plain(field) && *items == inside);
            }
            Thing::This => self.class.map(|class| class.name.clone()),
            Thing::Made(made) => self.made_by.get(&made.site).cloned(),
            _ => None,
        };
        let owner = class.and_then(|class| match self.member(&class, field) {
            Some(Member::Field(owner, _)) => Some(owner),
            _ => None,
        });
        grown.any(|(class, name, items)| {
            let same = class.is_empty() || owner.as_ref().is_none_or(|owner| owner == class);
            same && name == field && *items == inside
        })
    }
}

fn shared_refusal(changed: &str, missing: &str) -> String {
    format!(
        "`{changed}` is changed in place, and `{missing}` would not see that, as it does in \
         Dart. Store a copy in one of them"
    )
}
