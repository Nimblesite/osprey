//! What the names of a Dart function may hold at one point of it
//! ([FLAVOR-DART-COLLECTION-ALIASES]): which things each name, field and
//! collection may hold. The scan moves a `Heap` through the function, one
//! statement after another.
use super::alias_cells::Cells;
use super::alias_resizes::Resizing;
use super::alias_things::{Held, Obj, Objs, Part, Thing, Things};
use osprey_ast::fast_hash::FastSet;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

/// What names hold. A copy shares it until one of the two changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Names(Rc<BTreeMap<String, Objs>>);

impl Deref for Names {
    type Target = BTreeMap<String, Objs>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Names {
    /// Makes `name` hold `objs`, and answers what it held.
    pub(super) fn insert(&mut self, name: String, objs: Objs) -> Option<Objs> {
        if self.0.get(&name) == Some(&objs) {
            return Some(objs);
        }
        Rc::make_mut(&mut self.0).insert(name, objs)
    }

    pub(super) fn remove(&mut self, name: &str) -> Option<Objs> {
        if !self.0.contains_key(name) {
            return None;
        }
        Rc::make_mut(&mut self.0).remove(name)
    }
}

impl DerefMut for Names {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Rc::make_mut(&mut self.0)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Heap {
    pub(super) names: Names,
    pub(super) cells: Cells,
    /// The things with a place in two collections, or two places in one.
    pub(super) many: Rc<Objs>,
    /// The function literals code somewhere else may call.
    pub(super) escaped: Rc<Objs>,
    /// The things in a field that is not followed. Something may still read
    /// what they hold.
    pub(super) kept: Rc<Objs>,
    pub(super) resizing: Rc<Resizing>,
}

/// Adds `more` to `objs`, which others share until it changes.
pub(super) fn add(objs: &mut Rc<Objs>, more: &Objs) {
    if !objs.has_all(more) {
        Rc::make_mut(objs).union_with(more);
    }
}

impl Heap {
    /// Everything something holds.
    pub(super) fn held_things(&self) -> Objs {
        let held = self.cells.values().flat_map(|held| held.keys());
        held.copied().collect()
    }

    /// What `part` of `of` holds itself.
    pub(super) fn held(&self, things: &mut Things, of: Obj, part: &Part) -> Rc<Held> {
        let of = things.holder(of, part);
        let known = self.cells.get(&(of, part.clone())).cloned();
        known.unwrap_or_else(|| {
            let unseen = things.unseen(of, part);
            Rc::new(unseen.into_iter().map(|obj| (obj, false)).collect())
        })
    }

    /// What `obj` is a part of at last, when nothing was put anywhere between the
    /// two, so that `obj` still stands for what is there.
    /// Notes in `seen` whose parts it looked at.
    pub(super) fn is_as_given(
        &self,
        things: &Things,
        mut obj: Obj,
        seen: &mut FastSet<Obj>,
    ) -> Option<Obj> {
        while let Thing::Part(..) = things.get(obj) {
            obj = things.unseen_part_of(obj)?;
            let _new = seen.insert(obj);
            if self.cells.has(obj) {
                return None;
            }
        }
        Some(obj)
    }

    /// What `part` of any thing of `of` may hold. A lazy collection has the
    /// items of its source.
    pub(super) fn read(&self, things: &mut Things, of: &Objs, part: &Part) -> Objs {
        self.look(things, of.as_slice(), part, |_| {})
    }

    /// The same, which tells `seen` whose parts it looked at.
    pub(super) fn look(
        &self,
        things: &mut Things,
        of: &[Obj],
        part: &Part,
        mut seen: impl FnMut(Obj),
    ) -> Objs {
        if *part == Part::Item {
            return self.look_at_items(things, of, seen);
        }
        if let [single] = of {
            let holder = things.holder(*single, part);
            seen(holder);
            return self.read_holder_objs(things, holder, part);
        }
        self.look_many(things, of, part, seen)
    }

    fn look_many(
        &self,
        things: &mut Things,
        of: &[Obj],
        part: &Part,
        mut seen: impl FnMut(Obj),
    ) -> Objs {
        let mut holders = FastSet::default();
        let mut found = Vec::new();
        for obj in of.iter().rev() {
            let holder = things.holder(*obj, part);
            if holders.insert(holder) {
                seen(holder);
                self.read_holder(things, holder, part, |item| found.push(item));
            }
        }
        found.into_iter().collect()
    }

    fn read_holder_objs(&self, things: &mut Things, holder: Obj, part: &Part) -> Objs {
        let mut found = Vec::new();
        self.read_holder(things, holder, part, |item| found.push(item));
        found.into_iter().collect()
    }

    /// What the items of `of` are, those included that they take from others.
    fn look_at_items(&self, things: &mut Things, of: &[Obj], mut seen: impl FnMut(Obj)) -> Objs {
        let (mut found, mut met, mut left) = (FastSet::default(), FastSet::default(), of.to_vec());
        while let Some(obj) = left.pop() {
            if !met.insert(obj) {
                continue;
            }
            seen(obj);
            if let Some(sources) = self.unwritten_sources(obj) {
                left.extend(sources.keys());
            } else {
                let holder = things.holder(obj, &Part::Item);
                self.read_holder(things, holder, &Part::Item, |i| {
                    let _new = found.insert(i);
                });
            }
        }
        found.into_iter().collect()
    }

    fn unwritten_sources(&self, obj: Obj) -> Option<&Rc<Held>> {
        if !self.cells.has(obj) || self.cells.contains_key(&(obj, Part::Item)) {
            return None;
        }
        self.cells.get(&(obj, Part::Source))
    }

    /// Tells `found` what `part` of resolved `holder` holds itself.
    fn read_holder(&self, things: &mut Things, holder: Obj, part: &Part, found: impl FnMut(Obj)) {
        let known = self.cells.has(holder).then(|| (holder, part.clone()));
        match known.and_then(|key| self.cells.get(&key)) {
            Some(held) => held.keys().copied().for_each(found),
            None => things.unseen(holder, part).into_iter().for_each(found),
        }
    }

    /// Everything `of` leads to. Tells `seen` whose parts it looked at.
    pub(super) fn within(
        &self,
        things: &mut Things,
        of: &[Obj],
        mut seen: impl FnMut(Obj),
    ) -> Objs {
        let (mut found, mut visited, mut left) =
            (within_roots(things, of), FastSet::default(), of.to_vec());
        while let Some(obj) = left.pop() {
            if !visited.insert(obj) {
                continue;
            }
            seen(obj);
            if self.cells.has(obj) {
                self.push_children(obj, &mut found, &mut left);
            }
        }
        found.into_iter().collect()
    }

    fn push_children(&self, obj: Obj, found: &mut FastSet<Obj>, left: &mut Vec<Obj>) {
        for (_, held) in self.cells.of(obj) {
            left.extend(held.keys().copied().filter(|held| found.insert(*held)));
        }
    }

    /// Puts `objs` in `part` of `of`: `alone`, or beside what it holds.
    pub(super) fn put(
        &mut self,
        things: &mut Things,
        of: Obj,
        part: Part,
        objs: &Objs,
        alone: bool,
    ) {
        if things.is_unfollowed(&part) {
            let known = |obj: &&Obj| !matches!(things.root(**obj), Thing::World | Thing::This);
            self.keep(things, &objs.iter().filter(known).copied().collect());
            return;
        }
        let holder = things.holder(of, &part);
        let alone = alone && holder == of;
        let of = holder;
        let mut held = if alone {
            Rc::default()
        } else {
            self.held(things, of, &part)
        };
        for obj in objs {
            let twice = part == Part::Item && self.has_a_place(things, *obj, &held);
            hold(&mut held, *obj, twice);
        }
        self.cells.set((of, part), held);
    }

    /// Puts pre-merged `objs` into `part` of `of` (already resolved to its holder).
    pub(super) fn put_held(
        &mut self,
        things: &mut Things,
        of: Obj,
        part: Part,
        objs: &Held,
        alone: bool,
    ) {
        let mut held = if alone {
            Rc::default()
        } else {
            self.held(things, of, &part)
        };
        for (obj, repeated) in objs.iter() {
            let twice = *repeated || (part == Part::Item && self.has_a_place(things, *obj, &held));
            hold(&mut held, *obj, twice);
        }
        self.cells.set((of, part), held);
    }

    /// Whether `held` has the one object `obj`; notes a second place for it.
    fn has_a_place(&mut self, things: &Things, obj: Obj, held: &Held) -> bool {
        if !things.is_single(obj) {
            return false;
        }
        let has = held.contains_key(obj);
        if !self.many.contains(obj) && (has || self.is_item(obj)) {
            let _new = Rc::make_mut(&mut self.many).insert(obj);
        }
        has
    }

    /// Whether a collection holds `obj`.
    fn is_item(&self, obj: Obj) -> bool {
        let mut cells = self.cells.iter();
        cells.any(|((_, part), held)| *part == Part::Item && held.contains_key(obj))
    }

    /// Joins what other ways through the code left.
    pub(super) fn join(&mut self, things: &mut Things, others: impl IntoIterator<Item = Self>) {
        let mut cells = Vec::new();
        for other in others {
            for (name, objs) in other.names.iter() {
                if !self.names.get(name).is_some_and(|own| own.has_all(objs)) {
                    self.names.entry(name.clone()).or_default().union_with(objs);
                }
            }
            cells.push(other.cells);
            add(&mut self.many, &other.many);
            add(&mut self.escaped, &other.escaped);
            add(&mut self.kept, &other.kept);
            self.join_resizing(&other.resizing);
        }
        self.cells.join(things, cells);
    }

    /// The thing whose field holds each thing of `above`, and that field, as
    /// far as nothing was put there since the function started.
    pub(super) fn homes(&self, things: &Things, above: &Objs) -> BTreeSet<(Obj, String)> {
        let at_home = above.iter().filter_map(|obj| match things.get(*obj) {
            Thing::Part(of, Part::Field(field)) => Some((*of, field.to_string())),
            _ => None,
        });
        at_home
            .filter(|(of, field)| {
                let key = (*of, Part::field(field));
                !self.cells.contains_key(&key)
            })
            .collect()
    }

    /// Whether `base` has two places for one collection between it and
    /// `above`: `[row, row]`.
    pub(super) fn repeats(&self, base: &Objs, above: &Objs) -> bool {
        let mut below = base.clone();
        let mut left: Vec<Obj> = base.iter().copied().collect();
        let mut places: BTreeMap<Obj, usize> = BTreeMap::new();
        while let Some(obj) = left.pop() {
            let held = self.cells.get(&(obj, Part::Item));
            let held = held.into_iter().flat_map(|held| held.iter());
            for (item, twice) in held.filter(|(item, _)| above.contains(**item)) {
                if self.many.contains(*item) {
                    let known = places.entry(*item).or_insert(0);
                    *known = known.saturating_add(if *twice { 2 } else { 1 });
                }
                if below.insert(*item) {
                    left.push(*item);
                }
            }
        }
        places.values().any(|count| *count > 1)
    }

    /// Tells what `site` made before from what it is about to make. Most of a
    /// heap is about other sites, and stays as it is.
    pub(super) fn age(&mut self, things: &mut Things, site: usize) {
        things.anew.push(site);
        let fresh = things.fresh_at(site).to_vec();
        let ages = |objs: &Objs| fresh.iter().any(|obj| objs.contains(*obj));
        if self.names.values().any(ages) {
            for objs in self.names.values_mut() {
                *objs = objs.iter().map(|obj| things.aged(*obj, site)).collect();
            }
        }
        for objs in [&mut self.many, &mut self.escaped, &mut self.kept] {
            if ages(objs) {
                let told = objs.iter().map(|obj| things.aged(*obj, site));
                *objs = Rc::new(told.collect());
            }
        }
        for ((of, part), held) in self.cells.take_about(&fresh) {
            let key = (things.aged(of, site), part);
            let items = key.1 == Part::Item;
            let told = held.iter();
            let told = told.map(|(obj, twice)| (things.aged(*obj, site), *twice));
            let told: Held = told.collect();
            let known = self.cells.get(&key).cloned().unwrap_or_default();
            let both = |obj| known.contains_key(obj) && items && self.many.contains(obj);
            let older = told.iter();
            let older = older.map(|(obj, twice)| (*obj, *twice || both(*obj)));
            self.cells.add(key, &older.collect());
        }
    }
}

/// Adds `obj` to `held`, which others share until it changes.
fn hold(held: &mut Rc<Held>, obj: Obj, twice: bool) {
    if held.get(obj).is_none_or(|known| twice && !known) {
        Rc::make_mut(held).hold(obj, twice);
    }
}

fn within_roots(things: &mut Things, of: &[Obj]) -> FastSet<Obj> {
    let mut found = FastSet::default();
    for &obj in of {
        if things.is_given(obj) || matches!(things.root(obj), Thing::Made(made) if made.open) {
            let _new = found.insert(things.inside_of(obj));
        }
    }
    found
}

impl Heap {
    /// The things in a second place, those that code elsewhere has, and those
    /// that outlive the function.
    pub(super) fn sets(&self) -> [&Objs; 3] {
        [&*self.many, &*self.escaped, &*self.kept]
    }

    /// Whether something holds `obj`.
    pub(super) fn knows(&self, obj: Obj) -> bool {
        self.sets()
            .into_iter()
            .chain(self.names.values())
            .any(|objs| objs.contains(obj))
            || self.cells.values().any(|held| held.contains_key(obj))
    }

    /// Whether everything holds at most the same in `other`. Of the names, only
    /// `used` count.
    pub(super) fn has_all(&self, things: &Things, other: &Self, used: &BTreeSet<String>) -> bool {
        let has = |own: &Objs, objs: &Objs| own.has_all(objs);
        let named = |name: &String| match (self.names.get(name), other.names.get(name)) {
            (Some(own), Some(objs)) => has(own, objs),
            (None, Some(objs)) => objs.is_empty(),
            (_, None) => true,
        };
        used.iter().all(named)
            && has(&self.many, &other.many)
            && has(&self.escaped, &other.escaped)
            && has(&self.kept, &other.kept)
            && self.cells.is_known_with(things, &other.cells, true)
    }
}
