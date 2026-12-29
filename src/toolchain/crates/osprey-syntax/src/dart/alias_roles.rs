//! Keeps the summary of a large Dart function small
//! ([FLAVOR-DART-COLLECTION-ALIASES]). Past `TOLD_APART` new things, those with
//! the same role count as one. A role says what holds a thing: which fields,
//! whether a collection, whether the function answers it.
use super::alias_heap::{add, Heap};
use super::alias_outliving::{rename_opened, Taken};
use super::alias_scan::{Scan, Summary};
use super::alias_things::{Kind, Made, Obj, Objs, Part, Thing};
use std::collections::{BTreeMap, BTreeSet};

/// How many new things of a summary are told apart by what makes them.
const TOLD_APART: usize = 12;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    #[default]
    Object,
    Function,
    /// Everything else that holds what is shared.
    Other,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Role {
    held_as: BTreeSet<Part>,
    /// The parts of more than one thing that hold it.
    shared_as: BTreeSet<Part>,
    is_answered: bool,
    is_kept: bool,
    what: What,
}

impl Scan<'_> {
    /// Takes the new things of `heap` with the same role as one, when there are
    /// many of them. Answers whether there are.
    pub(super) fn by_role(&mut self, heap: &mut Heap, summary: &mut Summary) -> bool {
        let roles = self.roles_in(heap, &summary.answers);
        if roles.len() <= TOLD_APART {
            return false;
        }
        let mut same: BTreeMap<&Role, Vec<Obj>> = BTreeMap::new();
        for (obj, role) in &roles {
            same.entry(role).or_default().push(*obj);
        }
        let mut taken = Taken::new();
        for (role, objs) in same {
            // The function answers one of them, whichever that is.
            let single =
                objs.len() == 1 || role.is_answered && role.held_as.is_empty() && !role.is_kept;
            let one = self.in_role(role, &objs, single);
            taken.extend(objs.into_iter().map(|obj| (obj, one)));
        }
        let shared = Self::shared(&roles, &taken);
        *heap = self.renamed(heap, &taken);
        self.hold_elsewhere(heap, shared);
        let answers = std::mem::take(&mut summary.answers).into_iter();
        summary.answers = answers
            .map(|obj| taken.get(&obj).copied().unwrap_or(obj))
            .collect();
        rename_opened(summary, &taken);
        true
    }

    fn roles_in(&self, heap: &Heap, answers: &Objs) -> BTreeMap<Obj, Role> {
        let mut roles: BTreeMap<Obj, Role> = BTreeMap::new();
        let is_new = |obj: &Obj| matches!(self.things.get(*obj), Thing::Made(_));
        for ((of, part), held) in heap.cells.iter() {
            if is_new(of) {
                let _role = roles.entry(*of).or_default();
            }
            for part_of in held.keys().chain([of]).filter(|obj| !is_new(obj)) {
                let root = self.things.root_of(*part_of);
                if is_new(&root) {
                    let _role = roles.entry(root).or_default();
                }
            }
            for (obj, twice) in held.iter().filter(|(obj, _)| is_new(obj)) {
                let role = roles.entry(*obj).or_default();
                let new = role.held_as.insert(part.clone());
                if !new || *twice || *part == Part::Item && heap.many.contains(*obj) {
                    let _new = role.shared_as.insert(part.clone());
                }
            }
        }
        for obj in answers.iter().filter(|obj| is_new(obj)) {
            roles.entry(*obj).or_default().is_answered = true;
        }
        for obj in heap.kept.iter().chain(&*heap.escaped) {
            if let Some(role) = roles.get_mut(obj) {
                role.is_kept = true;
            }
        }
        for (obj, role) in &mut roles {
            if matches!(self.things.get(*obj), Thing::Made(made) if made.is_function()) {
                role.what = What::Function;
            }
        }
        roles
    }

    /// The thing that stands for `objs`, all in `role`.
    fn in_role(&mut self, role: &Role, objs: &[Obj], single: bool) -> Obj {
        let made = objs.iter().filter_map(|obj| match self.things.get(*obj) {
            Thing::Made(made) => Some(*made),
            _ => None,
        });
        let made: Vec<_> = made.collect();
        let next = self.roles.len();
        let nth = *self.roles.entry(role.clone()).or_insert(next);
        self.things.id(Thing::Made(Made {
            site: 0,
            nth,
            older: !single || made.iter().any(|made| made.older),
            open: made.iter().any(|made| made.open),
            kind: Kind::one_of(made.iter().map(|made| made.kind)),
        }))
    }

    /// What two things hold in the same field, by that field.
    fn shared(roles: &BTreeMap<Obj, Role>, taken: &Taken) -> BTreeMap<Part, Objs> {
        let mut shared: BTreeMap<Part, Objs> = BTreeMap::new();
        for (obj, role) in roles {
            let fields = role.shared_as.iter();
            for part in fields.filter(|part| matches!(part, Part::Field(_))) {
                let one = taken.get(obj).unwrap_or(obj);
                let _new = shared.entry(part.clone()).or_default().insert(*one);
            }
        }
        shared
    }

    /// Lets one more thing hold what is `shared`: those that do count as one
    /// from now on, and a change through one of them is missed by the others.
    fn hold_elsewhere(&mut self, heap: &mut Heap, shared: BTreeMap<Part, Objs>) {
        if shared.is_empty() {
            return;
        }
        let role = Role {
            is_kept: true,
            what: What::Other,
            ..Role::default()
        };
        let other = self.in_role(&role, &[], false);
        add(&mut heap.kept, &Objs::from([other]));
        for (part, objs) in shared {
            heap.put(&mut self.things, other, part, &objs, false);
        }
    }
}
