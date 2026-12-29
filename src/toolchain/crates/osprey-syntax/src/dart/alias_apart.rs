//! Which function literals do something to each other when code elsewhere runs
//! them ([FLAVOR-DART-COLLECTION-ALIASES]). One does when it writes what another
//! can come to. The others run by themselves, so that a new one does not make
//! those before it run again.
use super::alias_cells::Cells;
use super::alias_events::Event;
use super::alias_heap::Heap;
use super::alias_near::{Near, Reach};
use super::alias_replays::World;
use super::alias_scan::{Change, Scan};
use super::alias_things::{Obj, Objs, Thing, Things};
use osprey_ast::fast_hash::{FastMap, FastSet};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// What literals write, or make anew.
#[derive(Clone, Default)]
pub(super) struct Writes {
    /// The things, each by what it is a part of.
    pub(super) things: FastSet<Obj>,
    names: BTreeSet<String>,
    aged: BTreeSet<usize>,
    /// Whether whoever holds a thing that all may come to may see one of them.
    is_common: bool,
    /// Whether what a top-level variable holds is changed in place. Only whoever
    /// holds that very thing sees it, or something a function is given.
    is_top_level: bool,
    /// The things changed in place, and what they are in.
    above: Objs,
    /// The fields they were read from, and those of an object nothing tells.
    read: BTreeSet<String>,
    wild: BTreeSet<String>,
}

/// What literals hold where others may run.
#[derive(Clone, Default)]
pub(super) struct Sees {
    /// Whether it is something that all may come to.
    common: bool,
    /// Whether some of that is something a function is given.
    given: bool,
    /// What of it is held by a top-level variable.
    top_level: Objs,
    /// The fields it was read from, and those of an object nothing tells.
    read: BTreeSet<String>,
    wild: BTreeSet<String>,
    /// The fields that hold something.
    cells: BTreeSet<String>,
}

/// Which literals were found to do something to each other so far.
#[derive(Default)]
pub(super) struct Links {
    /// Of each literal that is linked to others, one that stands for them all.
    of: BTreeMap<usize, usize>,
}

impl Links {
    fn group(&self, site: usize) -> usize {
        let mut site = site;
        while let Some(next) = self.of.get(&site) {
            site = *next;
        }
        site
    }

    /// Links the literals at `one` and `other`. Answers whether that is new.
    fn link(&mut self, one: usize, other: usize) -> bool {
        let (one, other) = (self.group(one), self.group(other));
        one != other && self.of.insert(one, other).is_none()
    }
}

/// Literals that do something to each other, and what they can come to.
struct Group {
    /// Those that may run at the call, and all.
    sites: Vec<usize>,
    running: BTreeSet<usize>,
    reach: Reach,
}

impl Scan<'_> {
    /// What the literals at `sites` do from `heap`, those that are linked beside
    /// each other, and the names they use.
    pub(super) fn run_apart(
        &mut self,
        sites: &[usize],
        heap: &Heap,
    ) -> (Vec<Rc<World>>, BTreeSet<String>) {
        let running = self.running(sites, heap);
        let near = Near::of(heap, &self.things, &running);
        let reaches = running.iter().map(|site| (*site, self.reach(&near, *site)));
        let reaches: BTreeMap<usize, Reach> = reaches.collect();
        self.link_waiting(sites, &reaches, &near);
        loop {
            let groups = self.grouped(sites, &reaches);
            let mut worlds = Vec::new();
            let mut names = BTreeSet::new();
            for group in groups {
                worlds.push(self.run_group(&group, &near));
                names.extend(group.reach.names);
            }
            if !self.link_worlds(&worlds, &reaches, &near) {
                return (worlds, names);
            }
        }
    }

    /// The literals of `reaches` in groups that are linked, but for groups none
    /// of which may run at the call.
    fn grouped(&self, sites: &[usize], reaches: &BTreeMap<usize, Reach>) -> Vec<Group> {
        let mut groups: BTreeMap<usize, Group> = BTreeMap::new();
        for site in sites {
            let group = groups.entry(self.replays.links.group(*site));
            let group = group.or_insert_with(|| Group {
                sites: Vec::new(),
                running: BTreeSet::new(),
                reach: Reach::default(),
            });
            group.sites.push(*site);
        }
        for (site, reach) in reaches {
            if let Some(group) = groups.get_mut(&self.replays.links.group(*site)) {
                let _new = group.running.insert(*site);
                group.reach.add(reach);
            }
        }
        groups.into_values().collect()
    }

    /// Runs the literals of `group` until none finds anything new, if they did
    /// not yet. What holds a thing counts only if one of them writes that.
    fn run_group(&mut self, group: &Group, near: &Near<'_>) -> Rc<World> {
        let Group {
            sites,
            running,
            reach,
        } = group;
        let mut written = self.replays.last_of(sites);
        loop {
            let heap = near.part(&self.things, reach, &written, running);
            let world = self.settled(sites, &heap, &reach.names);
            let world =
                world.unwrap_or_else(|| self.settle(sites, &heap, &reach.names, &near.common));
            let before = written.len();
            written.extend(&world.writes.things);
            if written.len() == before {
                return world;
            }
        }
    }

    /// Links those of `reaches` that do not run at the call, but may in another,
    /// to all that can come to the same, and those that write what others use.
    fn link_waiting(&mut self, sites: &[usize], reaches: &BTreeMap<usize, Reach>, near: &Near<'_>) {
        let by = Reached::of(reaches);
        for (site, reach) in reaches {
            let summed = self.writes_summed(*site, near);
            let writes = if sites.contains(site) {
                summed
            } else {
                Writes {
                    things: reach.within.clone(),
                    names: reach.names.clone(),
                    ..summed
                }
            };
            let _new = by.link(*site, &writes, self);
        }
    }

    /// Links the literals that do something to each other as `worlds` say.
    /// Answers whether some were not linked before.
    fn link_worlds(
        &mut self,
        worlds: &[Rc<World>],
        reaches: &BTreeMap<usize, Reach>,
        near: &Near<'_>,
    ) -> bool {
        let by = Reached::of(reaches);
        let mut is_new = false;
        for world in worlds {
            let Some(site) = world.sites().next() else {
                continue;
            };
            let mut writes = world.writes.clone();
            for site in world.sites() {
                let summed = self.writes_summed(site, near);
                writes.is_common |= summed.is_common;
                writes.is_top_level |= summed.is_top_level;
                writes.above.extend(&summed.above);
                writes.wild.extend(summed.wild);
            }
            near.meet(&self.things, &mut writes);
            is_new |= by.link(site, &writes, self);
            let is_running = |site: &usize| worlds.iter().any(|world| world.has_run(*site));
            let waiting = reaches.keys().copied();
            let waiting = waiting.filter(|site| !self.is_over(*site) && !is_running(site));
            let may_be_seen = writes.is_common || writes.is_top_level || !writes.wild.is_empty();
            let waiting =
                waiting.filter(|site| may_be_seen && self.waiting_sees(*site, near).meets(&writes));
            let waiting: Vec<usize> = waiting.collect();
            let seen = worlds.iter().filter(|other| other.sees.meets(&writes));
            for other in seen.filter_map(|other| other.sites().next()).chain(waiting) {
                is_new |= self.replays.links.link(site, other);
            }
        }
        is_new
    }

    /// What the literal at `site` sees that does not run at the call.
    fn waiting_sees(&self, site: usize, near: &Near<'_>) -> Sees {
        let literal = self.literals.get(&site);
        let mut held = literal.map_or_else(Objs::new, |literal| literal.holds.clone());
        let captures = literal.into_iter().flat_map(|literal| &literal.captures);
        for name in captures {
            held.extend(near.heap.names.get(name).into_iter().flatten());
        }
        if let Some(world) = self.replays.last_with(site) {
            held.extend(world.held.get(&site).into_iter().flatten());
        }
        let mut reach = self.reach(near, site);
        reach.add(&self.reach_held(near, &held));
        let mut sees = self.sees(&held, near.fields_in(&reach.within), &near.common);
        self.sees_held(&mut sees, near.held_in_all(&reach.within), &near.common);
        sees
    }

    /// What the literal at `site` writes wherever it is called.
    pub(super) fn writes_summed(&self, site: usize, near: &Near<'_>) -> Writes {
        let mut writes = Writes::default();
        let literal = self.literals.get(&site);
        for change in literal.into_iter().flat_map(|one| &one.summary.changes) {
            match change {
                Change::Lost(obj) => self.wrote(&mut writes, *obj, &near.common),
                Change::In(obj, of, _) => {
                    self.wrote(&mut writes, *obj, &near.common);
                    self.wrote(&mut writes, *of, &near.common);
                }
                Change::Name(name, _) => {
                    let _new = writes.names.insert(name.clone());
                }
            }
        }
        writes
    }

    fn wrote(&self, writes: &mut Writes, obj: Obj, common: &FastSet<Obj>) {
        let root = self.things.root_of(obj);
        let _new = writes.things.insert(root);
        let _new = writes.above.insert(obj);
        if matches!(self.things.get(root), Thing::World) {
            writes.is_top_level = true;
        } else {
            writes.is_common |= common.contains(&root) || self.is_anyones(root);
        }
    }

    fn is_anyones(&self, root: Obj) -> bool {
        matches!(
            self.things.get(root),
            Thing::World | Thing::This | Thing::Param(0, _)
        )
    }

    /// Whether `obj` is part of a thing that all may come to.
    pub(super) fn is_seen(&self, obj: Obj, common: &FastSet<Obj>) -> bool {
        let root = self.things.root_of(obj);
        common.contains(&root) || self.is_anyones(root)
    }

    /// Adds to `sees` what all may come to of what is `held`.
    pub(super) fn sees_held(
        &self,
        sees: &mut Sees,
        held: impl IntoIterator<Item = Obj>,
        common: &FastSet<Obj>,
    ) {
        // Nothing is given to a function without parameters that is no method.
        let function = self.project.functions.get(self.current);
        let is_called = function.is_none_or(|own| !own.params.is_empty() || own.class.is_some());
        for obj in held {
            if !self.is_seen(obj, common) {
                continue;
            }
            sees.common = true;
            match self.things.get(self.things.root_of(obj)) {
                Thing::World => {
                    let _new = sees.top_level.insert(obj);
                }
                root => sees.given |= is_called && !matches!(root, Thing::Made(_)),
            }
        }
    }

    /// What the literals of `world` wrote, which started from `heap`, where code
    /// may come to what is `common`.
    pub(super) fn writes(&self, world: &World, heap: &Heap, common: &FastSet<Obj>) -> Writes {
        let mut writes = Writes::default();
        for event in world.events.values().flat_map(|events| events.keys()) {
            self.wrote_in(&mut writes, event, common);
        }
        writes.read = world.state.cells.fields_of(&writes.above);
        let mut held = Writes::default();
        self.wrote_between(&mut held, heap, &world.state);
        writes.is_common |= held.is_common || held.things.iter().any(|root| common.contains(root));
        writes.things.extend(held.things);
        writes.names.extend(held.names);
        // The locals of the literals are their own.
        writes.names.retain(|name| heap.names.contains_key(name));
        writes.aged = world.aged.values().flatten().copied().collect();
        writes
    }

    pub(super) fn wrote_in(&self, writes: &mut Writes, event: &Event, common: &FastSet<Obj>) {
        for obj in event.changed() {
            self.wrote(writes, obj, common);
        }
        if let Event::Change { above, .. } = event {
            writes.above.extend(above);
        }
    }

    /// What `event` writes, where things hold what `heap` says.
    pub(super) fn event_writes(&self, event: &Event, heap: &Heap) -> Writes {
        let mut writes = Writes::default();
        self.wrote_in(&mut writes, event, &FastSet::default());
        let near = Near::of(heap, &self.things, &BTreeSet::new());
        near.meet(&self.things, &mut writes);
        writes
    }

    /// Adds what holds more in `after` than it did `before`.
    pub(super) fn wrote_between(&self, writes: &mut Writes, before: &Heap, after: &Heap) {
        for (key, held) in after.cells.iter() {
            let known = before.cells.get(key);
            if !known.is_some_and(|known| Rc::ptr_eq(known, held) || known == held) {
                let _new = writes.things.insert(self.things.root_of(key.0));
            }
        }
        let sets = [
            (&after.kept, &before.kept),
            (&after.many, &before.many),
            (&after.escaped, &before.escaped),
        ];
        for (after, before) in sets {
            let new = after.iter().filter(|obj| !before.contains(**obj));
            writes
                .things
                .extend(new.map(|obj| self.things.root_of(*obj)));
        }
        for (name, held) in after.names.iter() {
            if before.names.get(name).is_none_or(|known| known != held) {
                let _new = writes.names.insert(name.clone());
            }
        }
        writes.is_common |= writes.things.iter().any(|root| self.is_anyones(*root));
    }

    /// Whether what is in `reach` may be some of what another `writes`.
    pub(super) fn is_met(&self, reach: &Reach, writes: &Writes) -> bool {
        let made = |root: &Obj| self.things.made_at_any(*root);
        let is_aged = |root: &Obj| made(root).is_some_and(|made| writes.aged.contains(&made));
        writes.things.iter().any(|root| reach.within.contains(root))
            || writes.names.iter().any(|name| reach.names.contains(name))
            || !writes.aged.is_empty() && reach.within.iter().any(is_aged)
    }

    /// What literals see that hold `held` where others may run, and can come to
    /// the fields `cells`, where code may come to what is `common`.
    pub(super) fn sees(&self, held: &Objs, cells: BTreeSet<String>, common: &FastSet<Obj>) -> Sees {
        let named = |fields: BTreeSet<&str>| fields.into_iter().map(str::to_owned).collect();
        let mut sees = Sees {
            read: named(self.things.fields(held)),
            wild: named(self.things.wild_fields(held)),
            cells,
            ..Sees::default()
        };
        self.sees_held(&mut sees, held.iter().copied(), common);
        sees
    }
}

impl Writes {
    /// What things made anew at the sites `aged` change.
    pub(super) fn making(aged: BTreeSet<usize>) -> Self {
        Self {
            aged,
            ..Self::default()
        }
    }
}

impl Sees {
    /// Whether some of it may be what another `writes`, though nothing tells.
    /// It answers what `Meeting::is_with` does.
    pub(super) fn meets(&self, writes: &Writes) -> bool {
        writes.is_common && self.common
            || writes.is_top_level && self.given
            || !writes.above.is_disjoint(&self.top_level)
            || !writes.read.is_disjoint(&self.wild)
            || !writes.wild.is_disjoint(&self.read)
            || !writes.wild.is_disjoint(&self.cells)
    }
}

impl Near<'_> {
    /// Adds the fields that things changed in place were read from, or that hold
    /// them, and what an object that nothing tells may have there.
    fn meet(&self, things: &Things, writes: &mut Writes) {
        fn named(fields: BTreeSet<&str>) -> Vec<String> {
            fields.into_iter().map(str::to_owned).collect()
        }
        writes.wild.extend(named(things.wild_fields(&writes.above)));
        writes.read.extend(named(things.fields(&writes.above)));
        writes.read.extend(self.heap.cells.fields_of(&writes.above));
        if !writes.wild.is_empty() {
            writes.things.extend(self.held_in(things, &writes.wild));
        }
    }
}

impl Cells {
    /// The fields that hold one of `objs`.
    fn fields_of(&self, objs: &Objs) -> BTreeSet<String> {
        let holders = objs.iter().flat_map(|obj| self.holders(*obj));
        holders.filter_map(|(_, part)| part.name()).collect()
    }
}

/// Which literals can come to each thing.
struct Reached<'r> {
    things: FastMap<Obj, Vec<usize>>,
    names: BTreeMap<&'r str, Vec<usize>>,
}

impl<'r> Reached<'r> {
    fn of(reaches: &'r BTreeMap<usize, Reach>) -> Self {
        let mut reached = Self {
            things: FastMap::default(),
            names: BTreeMap::new(),
        };
        for (site, reach) in reaches {
            for root in &reach.within {
                reached.things.entry(*root).or_default().push(*site);
            }
            for name in &reach.names {
                reached.names.entry(name).or_default().push(*site);
            }
        }
        reached
    }

    /// Links the literal at `site`, which `writes` that, to all that can come to
    /// it. Answers whether one was not linked before.
    fn link(&self, site: usize, writes: &Writes, scan: &mut Scan<'_>) -> bool {
        let links = &mut scan.replays.links;
        let things = writes
            .things
            .iter()
            .filter_map(|root| self.things.get(root));
        let names = writes.names.iter();
        let names = names.filter_map(|name| self.names.get(name.as_str()));
        let mut is_new = false;
        for other in things.chain(names).flatten() {
            is_new |= links.link(site, *other);
        }
        if !writes.aged.is_empty() {
            for (root, others) in &self.things {
                let made = scan.things.made_at_any(*root);
                if made.is_some_and(|made| writes.aged.contains(&made)) {
                    for other in others {
                        is_new |= links.link(site, *other);
                    }
                }
            }
        }
        is_new
    }
}
