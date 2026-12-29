//! The part of a heap that function literals can reach when code elsewhere runs
//! them ([FLAVOR-DART-COLLECTION-ALIASES]). Nothing else changes what they do,
//! so it is left out, and stays as it is while they run.
use super::alias_cells::{Cells, Key};
use super::alias_heap::{add, Heap};
use super::alias_scan::Scan;
use super::alias_things::{Held, Obj, Objs, Part, Thing, Things};
use osprey_ast::fast_hash::{FastMap, FastSet};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// What a function literal can come to, each thing by what it is a part of.
#[derive(Clone, Default)]
pub(super) struct Reach {
    pub(super) within: FastSet<Obj>,
    pub(super) names: BTreeSet<String>,
    literals: BTreeSet<usize>,
}

impl Reach {
    pub(super) fn add(&mut self, other: &Self) {
        self.within.extend(&other.within);
        self.names.extend(other.names.iter().cloned());
        self.literals.extend(&other.literals);
    }
}

/// How the things in a heap hold each other.
pub(super) struct Near<'h> {
    pub(super) heap: &'h Heap,
    /// The parts of each thing, and what holds one of its parts.
    parts: FastMap<Obj, Vec<(&'h Key, &'h Rc<Held>)>>,
    holders: FastMap<Obj, Vec<Obj>>,
    /// What each function is given that something was put in, by its site.
    given: BTreeMap<usize, Vec<Obj>>,
    /// The things that code may come to without a literal's locals.
    pub(super) common: FastSet<Obj>,
}

impl<'h> Near<'h> {
    /// How they do in `heap`, where the functions at `literals` may run.
    pub(super) fn of(heap: &'h Heap, things: &Things, literals: &BTreeSet<usize>) -> Self {
        let mut near = Self {
            heap,
            parts: FastMap::default(),
            holders: FastMap::default(),
            given: BTreeMap::new(),
            common: FastSet::default(),
        };
        for (key, held) in heap.cells.iter() {
            let of = things.root_of(key.0);
            near.parts.entry(of).or_default().push((key, held));
            for obj in held.keys() {
                let holders = near.holders.entry(things.root_of(*obj));
                holders.or_default().push(of);
            }
        }
        near.find_common(things, literals);
        near
    }

    /// Finds what the functions at `literals` are given, and what code may come
    /// to without a literal's locals.
    fn find_common(&mut self, things: &Things, literals: &BTreeSet<usize>) {
        let mut common = Vec::new();
        for root in self.parts.keys().copied() {
            match things.get(root) {
                Thing::Param(scope, _) if literals.contains(scope) => {
                    self.given.entry(*scope).or_default().push(root);
                }
                Thing::Made(_) => {}
                _ => common.push(root),
            }
        }
        while let Some(root) = common.pop() {
            if self.common.insert(root) {
                common.extend(self.held_by(things, root));
            }
        }
    }

    /// What the parts of `root` hold, by what that is a part of.
    fn held_by<'n>(&'n self, things: &'n Things, root: Obj) -> impl Iterator<Item = Obj> + 'n {
        let parts = self.parts.get(&root).into_iter().flatten();
        let held = parts.flat_map(|(_, held)| held.keys());
        held.map(|obj| things.root_of(*obj))
    }

    /// The fields of the things in `within`.
    pub(super) fn fields_in(&self, within: &FastSet<Obj>) -> BTreeSet<String> {
        let parts = within.iter().filter_map(|root| self.parts.get(root));
        let parts = parts.flatten().filter_map(|((_, part), _)| part.name());
        parts.collect()
    }

    /// What the parts of the things in `within` hold.
    pub(super) fn held_in_all<'n>(
        &'n self,
        within: &'n FastSet<Obj>,
    ) -> impl Iterator<Item = Obj> + 'n {
        let parts = within.iter().filter_map(|root| self.parts.get(root));
        parts.flatten().flat_map(|(_, held)| held.keys().copied())
    }

    /// What the `fields` hold, and what is in that.
    pub(super) fn held_in(&self, things: &Things, fields: &BTreeSet<String>) -> FastSet<Obj> {
        let is_asked =
            |part: &Part| matches!(part, Part::Field(field) if fields.contains(&**field));
        let cells = self
            .heap
            .cells
            .iter()
            .filter(|((_, part), _)| is_asked(part));
        let held = cells.flat_map(|(_, held)| held.keys());
        let mut left: Vec<Obj> = held.map(|obj| things.root_of(*obj)).collect();
        let mut found = FastSet::default();
        while let Some(root) = left.pop() {
            if found.insert(root) {
                left.extend(self.held_by(things, root));
            }
        }
        found
    }

    /// What holds one of `roots`, and what holds that.
    fn around(&self, roots: Vec<Obj>, within: &FastSet<Obj>) -> FastSet<Obj> {
        let mut around = FastSet::default();
        let mut left = roots;
        while let Some(root) = left.pop() {
            for holder in self.holders.get(&root).into_iter().flatten() {
                let is_known = within.contains(holder) || self.common.contains(holder);
                if !is_known && around.insert(*holder) {
                    left.push(*holder);
                }
            }
        }
        around
    }

    /// What the parts of `root` hold, by the part.
    fn cells_of(&self, root: Obj) -> impl Iterator<Item = &(&'h Key, &'h Rc<Held>)> {
        self.parts.get(&root).into_iter().flatten()
    }

    /// The cells of what is at `roots`.
    fn whole_cells<'r>(
        &'r self,
        roots: impl Iterator<Item = &'r Obj> + 'r,
    ) -> impl Iterator<Item = (Key, Rc<Held>)> + 'r {
        let cells = roots.flat_map(|root| self.cells_of(*root));
        cells.map(|(key, held)| ((*key).clone(), Rc::clone(held)))
    }

    /// The cells of what is at `roots`, with only what `has` holds for in them.
    fn cells_with<'r>(
        &'r self,
        roots: &'r FastSet<Obj>,
        has: impl Fn(&Obj) -> bool + 'r,
    ) -> impl Iterator<Item = (Key, Rc<Held>)> + 'r {
        let cells = self.whole_cells(roots.iter());
        cells.filter_map(move |(key, held)| {
            let near = held.iter().filter(|(obj, _)| has(obj));
            let near: Held = near.map(|(obj, twice)| (*obj, *twice)).collect();
            (!near.is_empty()).then(|| (key, Rc::new(near)))
        })
    }

    /// What code elsewhere has, without the functions that are not at `running`.
    fn escaped_at(&self, things: &Things, running: &BTreeSet<usize>) -> Objs {
        let site = |obj: &Obj| things.made_at_any(*obj);
        let runs = |obj: &Obj| site(obj).is_none_or(|site| running.contains(&site));
        self.heap.escaped.iter().copied().filter(runs).collect()
    }

    /// The part of the heap in `reach`, and what holds the things in it that
    /// are `written`. Of the functions, only those at `running` may run.
    pub(super) fn part(
        &self,
        things: &Things,
        reach: &Reach,
        written: &FastSet<Obj>,
        running: &BTreeSet<usize>,
    ) -> Heap {
        let is_whole = |root: &Obj| reach.within.contains(root) || self.common.contains(root);
        let written = written.iter().copied().filter(is_whole).collect();
        let around = self.around(written, &reach.within);
        let is_near = |root: Obj| is_whole(&root) || around.contains(&root);
        let has = |obj: &Obj| is_near(things.root_of(*obj));
        let whole = reach.within.iter().chain(&self.common);
        let cells = self.whole_cells(whole).chain(self.cells_with(&around, has));
        self.with_cells(cells.collect(), has, things, running)
    }

    /// The same heap with only these `cells`, and with only the marks of the things that it `has`.
    fn with_cells(
        &self,
        cells: Cells,
        has: impl Fn(&Obj) -> bool + Copy,
        things: &Things,
        running: &BTreeSet<usize>,
    ) -> Heap {
        let all = |objs: &Objs| -> Rc<Objs> { Rc::new(objs.iter().copied().filter(has).collect()) };
        Heap {
            names: self.heap.names.clone(),
            cells,
            many: all(&self.heap.many),
            escaped: Rc::new(self.escaped_at(things, running)),
            kept: all(&self.heap.kept),
            ..Heap::default()
        }
    }
}

impl Scan<'_> {
    /// The literals at `sites`, and those that code elsewhere has in `heap` and
    /// that may do something.
    pub(super) fn running(&self, sites: &[usize], heap: &Heap) -> BTreeSet<usize> {
        let does = |site: &usize| {
            let literal = self.literals.get(site);
            literal.is_some_and(|one| !one.captures.is_empty() || !one.summary.changes.is_empty())
        };
        let escaped = heap.escaped.iter();
        let escaped = escaped.filter_map(|obj| self.things.made_at_any(*obj));
        escaped.filter(does).chain(sites.iter().copied()).collect()
    }

    /// Whether the function around the literal at `site` is over, so that it uses
    /// what its locals held then.
    pub(super) fn is_over(&self, site: usize) -> bool {
        let literal = self.literals.get(&site);
        literal.is_some_and(|literal| self.frames.len() < literal.outer)
    }

    /// What the literal at `site` can come to.
    pub(super) fn reach(&self, near: &Near<'_>, site: usize) -> Reach {
        self.reach_from(near, vec![site], Vec::new())
    }

    /// What code can come to that has `held`.
    pub(super) fn reach_held(&self, near: &Near<'_>, held: &Objs) -> Reach {
        let roots = held.iter().map(|obj| self.things.root_of(*obj));
        self.reach_from(near, Vec::new(), roots.collect())
    }

    /// What the literals at `running` and code that has `roots` can come to.
    pub(super) fn reach_all(
        &self,
        near: &Near<'_>,
        running: &BTreeSet<usize>,
        roots: FastSet<Obj>,
    ) -> Reach {
        let running = running.iter().copied().collect();
        self.reach_from(near, running, roots.into_iter().collect())
    }

    fn reach_from(&self, near: &Near<'_>, literals: Vec<usize>, roots: Vec<Obj>) -> Reach {
        let things = &self.things;
        let mut reach = Reach::default();
        let (mut literals, mut left) = (literals, roots);
        loop {
            if let Some(site) = literals.pop() {
                if reach.literals.insert(site) {
                    self.reach_captured(near, site, &mut reach, &mut left);
                }
            } else if let Some(root) = left.pop() {
                if !near.common.contains(&root) && reach.within.insert(root) {
                    literals.extend(things.function_site(root));
                    left.extend(near.held_by(things, root));
                }
            } else {
                return reach;
            }
        }
    }

    /// Adds the names that the literal at `site` uses, and to `left` what they
    /// hold.
    fn reach_captured(&self, near: &Near<'_>, site: usize, reach: &mut Reach, left: &mut Vec<Obj>) {
        left.extend(near.given.get(&site).into_iter().flatten());
        left.extend(self.functions_at(site));
        if self.is_over(site) {
            return;
        }
        let captures = self.literals.get(&site).map(|literal| &literal.captures);
        for name in captures.into_iter().flatten() {
            if let Some(held) = near.heap.names.get(name) {
                left.extend(held.iter().map(|obj| self.things.root_of(*obj)));
                let _new = reach.names.insert(name.clone());
            }
        }
    }
}

impl Held {
    /// The same with what `again` makes of some of it, if of any.
    fn with_again(&self, mut again: impl FnMut(Obj) -> Option<Obj>) -> Option<Self> {
        let mut anew = Self::default();
        for (obj, twice) in self.iter() {
            if let Some(obj) = again(*obj) {
                anew.hold(obj, *twice);
            }
        }
        if anew.is_empty() {
            return None;
        }
        for (obj, twice) in self.iter() {
            anew.hold(*obj, *twice);
        }
        Some(anew)
    }
}

impl Heap {
    /// The cells that `left` doesn't have as they are here, with what is made
    /// `again` in them.
    fn cells_again(&self, left: &Self, mut again: impl FnMut(Obj) -> Option<Obj>) -> Self {
        let mut older = Self::default();
        for (key, held) in self.cells.iter() {
            let left = left.cells.get(key);
            if left.is_some_and(|known| Rc::ptr_eq(known, held)) {
                continue;
            }
            let of = again(key.0);
            let anew = held.with_again(&mut again);
            if of.is_some() || anew.is_some() {
                let anew = anew.as_ref().unwrap_or(held);
                older.cells.add((of.unwrap_or(key.0), key.1.clone()), anew);
            }
        }
        older
    }

    /// Adds what literals left of the part of this that they can reach, and may
    /// have made anew what only the rest holds, if its site is `aged`.
    pub(super) fn beside(
        &mut self,
        things: &mut Things,
        left: &Self,
        aged: impl Fn(usize) -> bool,
    ) {
        let again = |things: &mut Things, obj: Obj| {
            let site = things.made_at(obj).filter(|site| aged(*site))?;
            Some(things.aged(obj, site))
        };
        let mut older = self.cells_again(left, |obj| again(things, obj));
        let anew = self.sets().map(|own| {
            let own = own.iter().filter_map(|obj| again(things, *obj));
            Rc::new(own.collect::<Objs>())
        });
        [older.many, older.escaped, older.kept] = anew;
        self.take_all(&older);
        self.take_all(left);
    }

    /// Adds all that `other` says something holds, but for names.
    fn take_all(&mut self, other: &Self) {
        self.cells.take_all(&other.cells);
        add(&mut self.many, &other.many);
        add(&mut self.escaped, &other.escaped);
        add(&mut self.kept, &other.kept);
    }
}
