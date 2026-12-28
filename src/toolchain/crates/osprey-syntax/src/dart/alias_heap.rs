//! What the names of a Dart function may hold at one point of it
//! ([FLAVOR-DART-COLLECTION-ALIASES]): which things each name, field and
//! collection may hold. The scan moves a `Heap` through the function, one
//! statement after another.
use super::alias_things::{Held, Obj, Objs, Part, Thing, Things};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Heap {
    pub(super) names: BTreeMap<String, Objs>,
    pub(super) cells: BTreeMap<(Obj, Part), Held>,
    /// The things with a place in two collections, or two places in one.
    pub(super) many: Objs,
    /// The function literals code somewhere else may call.
    pub(super) escaped: Objs,
    /// The things in a field that is not followed. Something may still read
    /// what they hold.
    pub(super) kept: Objs,
}

impl Heap {
    /// Everything something holds.
    pub(super) fn held_things(&self) -> Objs {
        let held = self.cells.values().flat_map(Held::keys);
        held.copied().collect()
    }

    /// What `part` of `of` holds itself.
    pub(super) fn held(&self, things: &mut Things, of: Obj, part: &Part) -> Held {
        let of = things.holder(of, part);
        let known = self.cells.get(&(of, part.clone())).cloned();
        known.unwrap_or_else(|| {
            let unseen = things.unseen(of, part);
            unseen.into_iter().map(|obj| (obj, false)).collect()
        })
    }

    /// What `part` of any thing of `of` may hold. A lazy collection has the
    /// items of its source.
    pub(super) fn read(&self, things: &mut Things, of: &Objs, part: &Part) -> Objs {
        let mut found = Objs::new();
        let mut seen = Objs::new();
        let mut left: Vec<Obj> = of.iter().copied().collect();
        while let Some(obj) = left.pop() {
            if !seen.insert(obj) {
                continue;
            }
            let own = *part != Part::Item || self.cells.contains_key(&(obj, Part::Item));
            if let Some(sources) = self.cells.get(&(obj, Part::Source)).filter(|_| !own) {
                left.extend(sources.keys());
                continue;
            }
            let of = things.holder(obj, part);
            match self.cells.get(&(of, part.clone())) {
                Some(held) => found.extend(held.keys()),
                None => found.extend(things.unseen(of, part)),
            }
        }
        found
    }

    /// Everything `of` leads to.
    pub(super) fn within(&self, things: &mut Things, of: &Objs) -> Objs {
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
            let from = (obj, Part::Item);
            for ((of, _), held) in self.cells.range(from..) {
                if *of != obj {
                    break;
                }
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
            self.kept.extend(objs.iter().filter(known));
            return;
        }
        let holder = things.holder(of, &part);
        let alone = alone && holder == of;
        let of = holder;
        let mut held = if alone {
            Held::new()
        } else {
            self.held(things, of, &part)
        };
        for obj in objs {
            let twice = part == Part::Item && self.has_a_place(things, *obj, &held);
            *held.entry(*obj).or_insert(false) |= twice;
        }
        let _before = self.cells.insert((of, part), held);
    }

    /// Whether `held` has the one object `obj`; notes a second place for it.
    fn has_a_place(&mut self, things: &Things, obj: Obj, held: &Held) -> bool {
        if !things.is_single(obj) {
            return false;
        }
        let mut items = self
            .cells
            .iter()
            .filter(|((_, part), _)| *part == Part::Item);
        if held.contains_key(&obj) || items.any(|(_, held)| held.contains_key(&obj)) {
            let _new = self.many.insert(obj);
        }
        held.contains_key(&obj)
    }

    /// Joins what other ways through the code left.
    pub(super) fn join(&mut self, things: &mut Things, others: impl IntoIterator<Item = Self>) {
        let mut ways = 1_usize;
        let cells = std::mem::take(&mut self.cells).into_iter();
        let mut cells: BTreeMap<_, _> = cells.map(|(key, held)| (key, (held, ways))).collect();
        for other in others {
            ways = ways.saturating_add(1);
            for (name, objs) in other.names {
                self.names.entry(name).or_default().extend(objs);
            }
            for (key, held) in other.cells {
                let (known, times) = cells.entry(key).or_default();
                *times = times.saturating_add(1);
                for (obj, twice) in held {
                    *known.entry(obj).or_insert(false) |= twice;
                }
            }
            self.many.extend(other.many);
            self.escaped.extend(other.escaped);
            self.kept.extend(other.kept);
        }
        // Where one way put nothing, there is still what was there before.
        for (((of, part), (held, times)), ways) in cells.iter_mut().zip(std::iter::repeat(ways)) {
            if *times < ways
                && let Some(obj) = things.unseen(*of, part)
            {
                let _known = held.entry(obj).or_insert(false);
            }
        }
        let cells = cells.into_iter();
        self.cells = cells.map(|(key, (held, _))| (key, held)).collect();
    }

    /// `goals`, and each collection one of them is an item of, at any depth,
    /// or a lazy collection reads.
    pub(super) fn above(&self, things: &Things, goals: &Objs) -> Objs {
        self.above_by(things, goals, |obj| {
            let around = self.cells.iter().filter(|((_, part), held)| {
                let inside = matches!(part, Part::Item | Part::Source | Part::Captured);
                inside && held.contains_key(&obj)
            });
            around.map(|((of, _), _)| *of).collect()
        })
    }

    /// The same, when `around` answers what one thing is in.
    pub(super) fn above_by(
        &self,
        things: &Things,
        goals: &Objs,
        around: impl Fn(Obj) -> Vec<Obj>,
    ) -> Objs {
        let mut seen = goals.clone();
        let mut left: Vec<Obj> = goals.iter().copied().collect();
        while let Some(obj) = left.pop() {
            left.extend(around(obj).into_iter().filter(|of| seen.insert(*of)));
            if let Thing::Part(of, Part::Item) = things.get(obj)
                && !self.cells.contains_key(&(*of, Part::Item))
                && seen.insert(*of)
            {
                left.push(*of);
            }
        }
        seen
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
            let held = held.into_iter().flatten();
            for (item, twice) in held.filter(|(item, _)| above.contains(item)) {
                if self.many.contains(item) {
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
        let names = self.names.values_mut();
        for objs in names.chain([&mut self.many, &mut self.escaped, &mut self.kept]) {
            if objs.iter().any(|obj| things.ages(*obj, site)) {
                *objs = objs.iter().map(|obj| things.aged(*obj, site)).collect();
            }
        }
        let cells = self.cells.iter().filter(|((of, _), held)| {
            things.ages(*of, site) || held.keys().any(|obj| things.ages(*obj, site))
        });
        let ageing: Vec<_> = cells.map(|(key, _)| key.clone()).collect();
        let ageing: Vec<_> = ageing
            .into_iter()
            .filter_map(|key| self.cells.remove_entry(&key))
            .collect();
        for ((of, part), held) in ageing {
            let mut older = Held::new();
            for (obj, twice) in held {
                *older.entry(things.aged(obj, site)).or_insert(false) |= twice;
            }
            let key = (things.aged(of, site), part);
            let items = key.1 == Part::Item;
            let known = self.cells.entry(key).or_default();
            for (obj, twice) in older {
                let both = known.contains_key(&obj) && items && self.many.contains(&obj);
                *known.entry(obj).or_insert(false) |= twice || both;
            }
        }
    }
}
