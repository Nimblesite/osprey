//! What the parts of things hold ([FLAVOR-DART-COLLECTION-ALIASES]). A large
//! function has thousands of these cells, and each call in it leaves most of them
//! as they were: a copy shares them all until one of the two changes.
use super::alias_things::{Held, Obj, Objs, Part, Thing, Things, Unseen};
use osprey_ast::fast_hash::{FastMap, FastSet};
use std::cell::{Cell, OnceCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Debug, Formatter};
use std::ops::Deref;
use std::rc::Rc;

/// A part of a thing.
pub(super) type Key = (Obj, Part);
type Known = BTreeMap<Key, Rc<Held>>;
/// Whether the cells at the first address hold those at the second. Keeps both,
/// so that no others come to those addresses.
pub(super) type Compared = FastMap<(usize, usize, bool), (bool, Rc<Known>, Rc<Known>)>;
/// How many answers are kept.
const COMPARED: usize = 4096;
/// How many ask what is around a thing before all holders are found.
const FEW: usize = 4;
/// How many cells are put or taken out before what holds each thing is found anew.
const LATE: usize = 32;
/// Each thing with a part that holds it, in the order of the things.
type Holders = Vec<(Obj, Key)>;

#[derive(Clone, Default)]
pub(super) struct Cells {
    known: Rc<Known>,
    /// Found when it is first asked for, and again after a change.
    holders: OnceCell<Rc<Holders>>,
    /// The things with a cell, found the same way.
    owners: OnceCell<Rc<FastSet<Obj>>>,
    /// The cells that were put since those two were found.
    late: Vec<Key>,
    /// How often [`Cells::above`] went through all cells.
    asked: Cell<usize>,
}

impl Debug for Cells {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.known.fmt(f)
    }
}

impl PartialEq for Cells {
    fn eq(&self, other: &Self) -> bool {
        self.known == other.known
    }
}

impl Eq for Cells {}

impl Deref for Cells {
    type Target = Known;

    fn deref(&self) -> &Known {
        &self.known
    }
}

impl FromIterator<(Key, Held)> for Cells {
    fn from_iter<I: IntoIterator<Item = (Key, Held)>>(cells: I) -> Self {
        let cells = cells.into_iter();
        cells.map(|(key, held)| (key, Rc::new(held))).collect()
    }
}

impl FromIterator<(Key, Rc<Held>)> for Cells {
    fn from_iter<I: IntoIterator<Item = (Key, Rc<Held>)>>(cells: I) -> Self {
        Self {
            known: Rc::new(cells.into_iter().collect()),
            ..Self::default()
        }
    }
}

impl Cells {
    /// The cells, to change them.
    pub(super) fn change(&mut self) -> &mut Known {
        let _stale = (self.holders.take(), self.owners.take(), self.asked.take());
        self.late.clear();
        Rc::make_mut(&mut self.known)
    }

    /// The cells, to put the one at `key` only.
    fn put(&mut self, key: &Key) -> &mut Known {
        let is_found = self.holders.get().is_some() || self.owners.get().is_some();
        if !is_found || self.late.len() >= LATE {
            return self.change();
        }
        if !self.late.contains(key) {
            self.late.push(key.clone());
        }
        Rc::make_mut(&mut self.known)
    }

    /// The same for all of `more`.
    fn put_all(&mut self, more: Vec<(Key, Rc<Held>)>) {
        if more.len() >= LATE {
            self.change().extend(more);
            return;
        }
        for (key, held) in more {
            let _before = self.put(&key).insert(key, held);
        }
    }

    /// Finds what holds each thing, for all copies made from now on.
    pub(super) fn index(&self) {
        let _found = self.holders.get_or_init(|| Rc::new(self.find_holders()));
    }

    /// The parts that hold `obj`.
    pub(super) fn holders(&self, obj: Obj) -> impl Iterator<Item = &Key> {
        // Where only one of the two was found, the other is as of now.
        let holders = self.holders.get_or_init(|| Rc::new(self.find_holders()));
        let first = holders.partition_point(|(held, _)| *held < obj);
        let from = holders.get(first..).unwrap_or(&[]).iter();
        let from = from.take_while(move |(held, _)| *held == obj);
        let mut keys: Vec<&Key> = from.map(|(_, key)| key).collect();
        if !self.late.is_empty() {
            keys.retain(|key| !self.late.contains(*key));
            let holds = |key: &&Key| self.get(*key).is_some_and(|held| held.contains_key(obj));
            keys.extend(self.late.iter().filter(holds));
            keys.sort_unstable();
        }
        keys.into_iter()
    }

    /// Takes `obj` out of all that holds it.
    pub(super) fn forget(&mut self, obj: Obj) {
        let holders: Vec<Key> = self.holders(obj).cloned().collect();
        for key in holders {
            let held = self.get(&key).into_iter().flat_map(|held| held.iter());
            let left = held.filter(|(own, _)| **own != obj);
            let left: Held = left.map(|(own, twice)| (*own, *twice)).collect();
            self.set(key, Rc::new(left));
        }
    }

    /// What the parts of `obj` hold.
    pub(super) fn of(&self, obj: Obj) -> impl Iterator<Item = (&Key, &Rc<Held>)> {
        let first = (obj, Part::Item);
        let next = (obj.saturating_add(1), Part::Item);
        self.range(first..next)
    }

    /// What the parts of each of `objs` hold.
    pub(super) fn of_all<'c>(
        &'c self,
        objs: &'c Objs,
    ) -> impl Iterator<Item = (&'c Key, &'c Rc<Held>)> {
        let owners = objs.iter().filter(|obj| self.has(**obj));
        owners.flat_map(|obj| self.of(*obj))
    }

    /// Whether something was put in a part of `obj`.
    pub(super) fn has(&self, obj: Obj) -> bool {
        if !self.late.is_empty() {
            return self.of(obj).next().is_some();
        }
        let find = || Rc::new(self.keys().map(|(of, _)| *of).collect());
        self.owners.get_or_init(find).contains(&obj)
    }

    fn find_holders(&self) -> Holders {
        let cells = self.iter();
        let holders = cells.flat_map(|(key, held)| held.keys().map(move |obj| (*obj, key.clone())));
        let mut holders: Holders = holders.collect();
        // Those of one thing stay in the order of the cells.
        holders.sort_by_key(|(obj, _)| *obj);
        holders
    }

    /// Takes out the cells of `objs`, and those that hold one of them.
    pub(super) fn take_about(&mut self, objs: &[Obj]) -> Vec<(Key, Rc<Held>)> {
        let mut keys: BTreeSet<Key> = BTreeSet::new();
        for obj in objs {
            keys.extend(self.of(*obj).map(|(key, _)| key.clone()));
            keys.extend(self.holders(*obj).cloned());
        }
        let keys = keys.into_iter();
        keys.filter_map(|key| self.put(&key).remove_entry(&key))
            .collect()
    }

    /// Makes `key` hold `held`.
    pub(super) fn set(&mut self, key: Key, held: Rc<Held>) {
        if self.get(&key) != Some(&held) {
            let _before = self.put(&key).insert(key, held);
        }
    }

    /// Adds what the cells of other ways through the code hold. Where one of the
    /// ways put nothing, there is still what was there before.
    pub(super) fn join(&mut self, things: &mut Things, others: Vec<Self>) {
        let mut missing = BTreeSet::new();
        for other in others {
            if Rc::ptr_eq(&self.known, &other.known) {
                continue;
            }
            let more = self.lacks(&other, &mut missing);
            self.put_all(more);
        }
        for key in missing {
            self.hold_unseen(things, key);
        }
    }

    /// The cell `key` may hold what was there before anybody looked.
    fn hold_unseen(&mut self, things: &mut Things, key: Key) {
        let Some(obj) = things.unseen(key.0, &key.1) else {
            return;
        };
        let known = self.get(&key);
        if known.is_some_and(|held| !held.contains_key(obj)) {
            let held = self.put(&key).entry(key).or_default();
            Rc::make_mut(held).hold(obj, false);
        }
    }

    /// Makes `key` hold `held` too.
    pub(super) fn add(&mut self, key: Key, held: &Held) {
        let known = Rc::make_mut(self.put(&key).entry(key).or_default());
        for (obj, twice) in held.iter() {
            known.hold(*obj, *twice);
        }
    }

    /// Adds all that the cells of `other` hold.
    pub(super) fn take_all(&mut self, other: &Self) {
        if Rc::ptr_eq(&self.known, &other.known) {
            return;
        }
        let more = self.lacks(other, &mut BTreeSet::new());
        self.put_all(more);
    }

    /// Whether the cells are the same as in `other`, or with `is_many` hold all
    /// that is held there. The same two are often asked about again.
    pub(super) fn is_known_with(&self, things: &Things, other: &Self, is_many: bool) -> bool {
        if Rc::ptr_eq(&self.known, &other.known) {
            return true;
        }
        let address = |cells: &Self| Rc::as_ptr(&cells.known).addr();
        let key = (address(self), address(other), is_many);
        let mut compared = things.compared.borrow_mut();
        if !compared.contains_key(&key) && compared.len() >= COMPARED {
            compared.clear();
        }
        let is_same = || !is_many && self.known == other.known;
        let is_known = || is_same() || (is_many && self.has_all(things, other));
        let compare = || (is_known(), Rc::clone(&self.known), Rc::clone(&other.known));
        compared.entry(key).or_insert_with(compare).0
    }

    /// Whether each part holds all here that it holds in `other`.
    fn has_all(&self, things: &Things, other: &Self) -> bool {
        let mut others = other.iter().peekable();
        let all =
            self.iter().all(
                |(key, known)| match others.next_if(|(other, _)| *other == key) {
                    Some((_, held)) => both(known, held).is_none(),
                    None => match things.unseen_in(key.0, &key.1) {
                        Unseen::Nothing => true,
                        Unseen::Whole => known.contains_key(key.0),
                        Unseen::Part => {
                            let part = things.find(&Thing::Part(key.0, key.1.clone()));
                            part.is_some_and(|part| known.contains_key(part))
                        }
                    },
                },
            );
        // One that is not here is still in line.
        all && others.next().is_none()
    }

    /// The cells of `other` that are not the same here, with what both hold.
    /// Notes in `missing` those that only one of the two has.
    fn lacks(&self, other: &Self, missing: &mut BTreeSet<Key>) -> Vec<(Key, Rc<Held>)> {
        let mut more = Vec::new();
        let mut own = self.iter().peekable();
        for (key, held) in other.iter() {
            while let Some((before, _)) = own.next_if(|(own, _)| *own < key) {
                let _new = missing.insert(before.clone());
            }
            let known = own.next_if(|(own, _)| *own == key);
            missing.extend(known.is_none().then(|| key.clone()));
            let all = || Some(Rc::clone(held));
            let held = known.map_or_else(all, |(_, known)| both(known, held));
            more.extend(held.map(|held| (key.clone(), held)));
        }
        missing.extend(own.map(|(key, _)| key.clone()));
        more
    }

    /// `goals`, and each collection one of them is an item of, at any depth, or
    /// a lazy collection reads.
    pub(super) fn above(&self, things: &Things, goals: &Objs) -> Objs {
        let mut seen = goals.clone();
        // Finding all holders pays once more than a few ask.
        let asked = self.asked.get();
        if self.holders.get().is_none() && asked < FEW {
            self.asked.set(asked.saturating_add(1));
            while self.adds_around(things, &mut seen) {}
            return seen;
        }
        let mut left: Vec<Obj> = goals.iter().copied().collect();
        while let Some(obj) = left.pop() {
            let holders = self.holders(obj).filter(|(_, part)| part.is_inside());
            let around = holders
                .map(|(of, _)| *of)
                .chain(self.unseen_in(things, obj));
            left.extend(around.filter(|of| seen.insert(*of)));
        }
        seen
    }

    /// Adds what holds one of `seen` inside, and answers whether that is new.
    fn adds_around(&self, things: &Things, seen: &mut Objs) -> bool {
        let count = seen.len();
        for ((of, part), held) in self.iter() {
            if part.is_inside() && held.keys().any(|obj| seen.contains(*obj)) {
                let _new = seen.insert(*of);
            }
        }
        let around = seen.iter().filter_map(|obj| self.unseen_in(things, *obj));
        let around: Vec<Obj> = around.collect();
        seen.extend(around);
        seen.len() != count
    }

    /// The collection that `obj` is an item of, if nothing was put in it.
    fn unseen_in(&self, things: &Things, obj: Obj) -> Option<Obj> {
        match things.get(obj) {
            Thing::Part(of, Part::Item) if !self.contains_key(&(*of, Part::Item)) => Some(*of),
            _ => None,
        }
    }

    /// Whether `obj`, or something it is in, is one that `is_goal`.
    pub(super) fn leads_out(&self, obj: Obj, is_goal: impl Fn(Obj) -> bool) -> bool {
        let mut seen = Objs::from([obj]);
        let mut left = vec![obj];
        while let Some(obj) = left.pop() {
            if is_goal(obj) {
                return true;
            }
            let around = self.holders(obj).map(|(of, _)| *of);
            left.extend(around.filter(|of| seen.insert(*of)));
        }
        false
    }
}

/// What `known` and `more` hold, unless `known` holds all of that.
fn both(known: &Rc<Held>, more: &Rc<Held>) -> Option<Rc<Held>> {
    if Rc::ptr_eq(known, more) {
        return None;
    }
    let is_new =
        |(obj, twice): &(&Obj, &bool)| known.get(**obj).is_none_or(|known| **twice && !known);
    let mut new = more.iter().filter(is_new).peekable();
    let _some = new.peek()?;
    let mut both = Rc::clone(known);
    let held = Rc::make_mut(&mut both);
    for (obj, twice) in new {
        held.hold(*obj, *twice);
    }
    Some(both)
}
