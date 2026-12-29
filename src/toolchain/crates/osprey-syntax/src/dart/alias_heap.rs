//! What the names of a Dart function may hold at one point of it
//! ([FLAVOR-DART-COLLECTION-ALIASES]): which things each name, field and
//! collection may hold. The scan moves a `Heap` through the function, one
//! statement after another.
use super::alias_cells::Cells;
use super::alias_things::{Held, Obj, Objs, Part, Thing, Things};
use osprey_ast::fast_hash::FastSet;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Heap {
    pub(super) names: BTreeMap<String, Objs>,
    pub(super) cells: Cells,
    /// The things with a place in two collections, or two places in one.
    pub(super) many: Rc<Objs>,
    /// The function literals code somewhere else may call.
    pub(super) escaped: Rc<Objs>,
    /// The things in a field that is not followed. Something may still read
    /// what they hold.
    pub(super) kept: Rc<Objs>,
}

/// Adds `more` to `objs`, which others share until it changes.
pub(super) fn add(objs: &mut Rc<Objs>, more: &Objs) {
    if !objs.has_all(more) {
        Rc::make_mut(objs).extend(more);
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
        self.look(things, of, part, |_| {})
    }

    /// The same, which tells `seen` whose parts it looked at.
    pub(super) fn look(
        &self,
        things: &mut Things,
        of: &Objs,
        part: &Part,
        mut seen: impl FnMut(Obj),
    ) -> Objs {
        if *part != Part::Item {
            let mut found = Vec::new();
            for obj in of.iter().rev() {
                seen(things.holder(*obj, part));
                self.read_one(things, *obj, part, |obj| found.push(obj));
            }
            return found.into_iter().collect();
        }
        let mut found = Objs::new();
        let mut met = Objs::new();
        let mut left: Vec<Obj> = of.iter().copied().collect();
        while let Some(obj) = left.pop() {
            if !met.insert(obj) {
                continue;
            }
            seen(obj);
            let own = self.cells.contains_key(&(obj, Part::Item));
            let sources = || self.cells.get(&(obj, Part::Source));
            if let Some(sources) = (!own).then(sources).flatten() {
                left.extend(sources.keys());
                continue;
            }
            self.read_one(things, obj, part, |obj| {
                let _new = found.insert(obj);
            });
        }
        found
    }

    /// Tells `found` what `part` of `of` holds itself.
    fn read_one(&self, things: &mut Things, of: Obj, part: &Part, found: impl FnMut(Obj)) {
        let of = things.holder(of, part);
        let known = self.cells.has(of).then(|| (of, part.clone()));
        match known.and_then(|key| self.cells.get(&key)) {
            Some(held) => held.keys().copied().for_each(found),
            None => things.unseen(of, part).into_iter().for_each(found),
        }
    }

    /// Everything `of` leads to. Tells `seen` whose parts it looked at.
    pub(super) fn within(&self, things: &mut Things, of: &Objs, mut seen: impl FnMut(Obj)) -> Objs {
        let mut found = Objs::new();
        let mut left: Vec<Obj> = of.iter().copied().collect();
        for obj in of {
            if things.is_given(*obj) || matches!(things.root(*obj), Thing::Made(made) if made.open)
            {
                let root = things.root_of(*obj);
                let _new = found.insert(things.id(Thing::Inside(root)));
            }
        }
        while let Some(obj) = left.pop() {
            seen(obj);
            for (_, held) in self.cells.of(obj) {
                left.extend(held.keys().filter(|held| found.insert(**held)));
            }
        }
        found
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
            add(
                &mut self.kept,
                &objs.iter().filter(known).copied().collect(),
            );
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
            for (name, objs) in other.names {
                self.names.entry(name).or_default().extend(objs);
            }
            cells.push(other.cells);
            add(&mut self.many, &other.many);
            add(&mut self.escaped, &other.escaped);
            add(&mut self.kept, &other.kept);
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
        for objs in self.names.values_mut() {
            if objs.iter().any(|obj| things.ages(*obj, site)) {
                *objs = objs.iter().map(|obj| things.aged(*obj, site)).collect();
            }
        }
        for objs in [&mut self.many, &mut self.escaped, &mut self.kept] {
            if objs.iter().any(|obj| things.ages(*obj, site)) {
                let aged = objs.iter().map(|obj| things.aged(*obj, site));
                *objs = Rc::new(aged.collect());
            }
        }
        let cells = self.cells.iter().filter(|((of, _), held)| {
            things.ages(*of, site) || held.keys().any(|obj| things.ages(*obj, site))
        });
        let ageing: Vec<_> = cells.map(|(key, _)| key.clone()).collect();
        if ageing.is_empty() {
            return;
        }
        let cells = self.cells.change();
        let ageing: Vec<_> = ageing
            .into_iter()
            .filter_map(|key| cells.remove_entry(&key))
            .collect();
        for ((of, part), held) in ageing {
            let mut older = Held::default();
            for (obj, twice) in held.iter() {
                older.hold(things.aged(*obj, site), *twice);
            }
            let key = (things.aged(of, site), part);
            let items = key.1 == Part::Item;
            let known = Rc::make_mut(cells.entry(key).or_default());
            for (obj, twice) in older.iter() {
                let both = known.contains_key(*obj) && items && self.many.contains(*obj);
                known.hold(*obj, *twice || both);
            }
        }
    }
}

/// Adds `obj` to `held`, which others share until it changes.
fn hold(held: &mut Rc<Held>, obj: Obj, twice: bool) {
    if held.get(obj).is_none_or(|known| twice && !known) {
        Rc::make_mut(held).hold(obj, twice);
    }
}
