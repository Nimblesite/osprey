//! What function literals do when code elsewhere may run them
//! ([FLAVOR-DART-COLLECTION-ALIASES]). Every call may run every literal that
//! code elsewhere has, and so may every call in those. They are not run inside
//! each other: each runs from all that things may hold where any may run it,
//! next to what the others did so far, until none finds anything new.
use super::alias_again::News;
use super::alias_apart::{Links, Sees, Writes};
use super::alias_events::{Event, Written};
use super::alias_heap::{Heap, Names};
use super::alias_literals::Runs;
use super::alias_scan::{Building, Point, Scan};
use super::alias_things::{Obj, Objs};
use osprey_ast::fast_hash::{FastMap, FastSet};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// How many times the literals run from anew before what things held the last
/// time counts too, so that the next time is soon covered.
const APART: usize = 1;

/// The changes seen since a literal started, to tell where it may run, and where
/// each is written.
type Events = FastMap<Rc<Event>, Written>;

/// How many times what is known of the literals and names changed.
type Version = (usize, usize);

/// What function literals do beside each other.
#[derive(Clone, Default)]
pub(super) struct World {
    version: Version,
    /// All that things may hold where one of them runs, or stops for others.
    pub(super) state: Heap,
    /// Whether nothing they do is refused here, since calls of them are followed.
    pub(super) quiet: bool,
    /// What each of them changes, and the sites where it makes something anew.
    pub(super) events: BTreeMap<usize, Events>,
    pub(super) aged: BTreeMap<usize, BTreeSet<usize>>,
    /// Whether one of them changes what a function is given.
    pub(super) gives: bool,
    /// What became new, and how much of that there was when each literal last
    /// ran.
    pub(super) log: Vec<Rc<News>>,
    pub(super) ran: BTreeMap<usize, usize>,
    /// The literals that ran while each did.
    pub(super) inner: BTreeMap<usize, BTreeSet<usize>>,
    /// Those that ran in this turn.
    pub(super) turn: BTreeSet<usize>,
    /// What they wrote, once they are settled.
    pub(super) writes: Writes,
    /// What each holds where another may run.
    pub(super) held: BTreeMap<usize, Objs>,
    pub(super) sees: Sees,
}

impl World {
    pub(super) fn has_run(&self, site: usize) -> bool {
        self.ran.contains_key(&site)
    }

    /// The literals that ran.
    pub(super) fn sites(&self) -> impl Iterator<Item = usize> + '_ {
        self.ran.keys().copied()
    }
}

/// A literal that is running.
#[derive(Default)]
pub(super) struct Open {
    site: usize,
    /// What it changed so far.
    events: Events,
    /// How much the others had done when it was last told of their changes, and
    /// how many functions around were told too.
    told: (usize, usize),
    /// What of the things given to a function was read later then.
    given: Vec<(String, Objs)>,
    /// What things held then, once they had run at `sites`.
    left: Heap,
    sites: Vec<usize>,
    /// How many `try` bodies are around it, with the one it is taken as.
    pub(super) tries: usize,
    /// What names hold where it was made to run.
    around: Names,
}

/// What function literals did since the scan of the function started.
#[derive(Default)]
pub(super) struct Replays {
    /// Where nothing new was found any more, the last one last.
    settled: Vec<Rc<World>>,
    /// The last ones that were done beside each other, and all they do.
    beside: Option<(Vec<Rc<World>>, Rc<World>)>,
    /// Which of them do something to each other.
    pub(super) links: Links,
    /// Where something may be.
    pub(super) world: World,
    /// The changes that were refused somewhere.
    pub(super) refused: FastSet<Rc<Event>>,
    /// The literals that are running.
    pub(super) open: Vec<Open>,
    /// Whether it is told what others did.
    pub(super) is_telling: bool,
    /// How many functions around were told of it already.
    pub(super) has_told: usize,
    /// The same where no literal runs.
    outside: Option<Outside>,
    /// The names that some literal uses.
    pub(super) used: BTreeSet<String>,
    /// How often a literal was found to do something else.
    pub(super) changed: usize,
}

/// A world, how many functions around were told of it, and what of the things
/// given to a function was read later then.
type Outside = (Rc<World>, usize, Vec<(String, Objs)>);

impl Replays {
    /// Notes that the literal that runs changed something itself.
    pub(super) fn heard(&mut self, event: Event, pos: Option<(u32, u32)>) {
        if self.is_telling {
            return;
        }
        if let Some(open) = self.open.last_mut() {
            open.events.entry(Rc::new(event)).or_default().extend(pos);
        }
    }

    /// How many functions around know already what they are told.
    pub(super) fn has_told(&self) -> usize {
        if self.is_telling {
            self.has_told
        } else {
            0
        }
    }

    /// Notes that only the first `count` functions around are left.
    pub(super) fn left_in(&mut self, count: usize) {
        for open in &mut self.open {
            open.told.1 = open.told.1.min(count);
        }
        if let Some((_, told, _)) = &mut self.outside {
            *told = count.min(*told);
        }
    }

    /// Notes that the first `count` functions around are told what `world` does,
    /// with what of the things `given` to one is read later. Answers how many
    /// knew.
    pub(super) fn tells(
        &mut self,
        world: &Rc<World>,
        count: usize,
        given: Vec<(String, Objs)>,
    ) -> usize {
        let log = world.log.len();
        let known = if let Some(open) = self.open.last_mut() {
            let (before, told) = std::mem::replace(&mut open.told, (log, count));
            let was_given = std::mem::replace(&mut open.given, given);
            (before == log && was_given == open.given).then_some(told)
        } else {
            let before = self.outside.replace((Rc::clone(world), count, given));
            before.and_then(|(before, told, was_given)| {
                let (_, _, given) = self.outside.as_ref()?;
                (Rc::ptr_eq(&before, world) && was_given == *given).then_some(told)
            })
        };
        known.unwrap_or(0)
    }

    /// Where some of the literals at `sites` ran, the last one last.
    fn worlds_of<'r>(&'r self, sites: &'r [usize]) -> impl Iterator<Item = &'r Rc<World>> + Clone {
        let ran = |world: &&Rc<World>| sites.iter().any(|site| world.ran.contains_key(site));
        self.settled.iter().filter(ran)
    }

    /// Where the literal at `site` ran last.
    pub(super) fn last_with(&self, site: usize) -> Option<&World> {
        let mut settled = self.settled.iter().rev();
        settled
            .find(|world| world.has_run(site))
            .map(|last| &**last)
    }

    /// What the literals at `sites` wrote when they last ran.
    pub(super) fn last_of(&self, sites: &[usize]) -> FastSet<Obj> {
        let last = self.worlds_of(sites).last();
        last.map_or_else(FastSet::default, |last| last.writes.things.clone())
    }

    /// The changes that literals were found to make.
    pub(super) fn events(&self) -> impl Iterator<Item = &Event> {
        let worlds = self.settled.iter();
        let events = worlds.flat_map(|world| world.events.values());
        events.flat_map(|events| events.keys().map(|event| &**event))
    }

    pub(super) fn is_running(&self) -> bool {
        !self.open.is_empty()
    }
}

impl Scan<'_> {
    /// What the literals at `sites`, which nothing hides, do from `at` when code
    /// elsewhere runs them in any order, as often as it likes.
    pub(super) fn run_elsewhere(&mut self, sites: &[usize], at: &mut Point) {
        if self.replays.is_running() {
            if self.is_as_left(sites, at) {
                return;
            }
            let by = self.replaying.last().copied();
            self.meet(&at.heap, by);
            let _ran = self.run_each(sites, &at.heap);
            let mut world = std::mem::take(&mut self.replays.world);
            self.hold(&mut world, at);
            let used = std::mem::take(&mut self.replays.used);
            let world = Rc::new(world);
            self.do_as(&world, sites, &used, at);
            self.replays.used = used;
            self.replays.world = Rc::unwrap_or_clone(world);
            if let Some(open) = self.replays.open.last_mut() {
                open.left = at.heap.clone();
                open.sites = sites.to_vec();
            }
            return;
        }
        let (worlds, names) = self.run_apart(sites, &at.heap);
        let world = self.beside(worlds);
        self.do_as(&world, sites, &names, at);
    }

    /// Runs the literals at `sites`, which use `names`, from `heap` until none
    /// of them finds anything new.
    pub(super) fn settle(
        &mut self,
        sites: &[usize],
        heap: &Heap,
        names: &BTreeSet<String>,
        common: &FastSet<Obj>,
    ) -> Rc<World> {
        let known = self.replays.worlds_of(sites);
        let ran = |world: &World| sites.iter().filter(|site| world.has_run(**site)).count();
        let count = known.clone().count();
        let last = known.max_by_key(|world| ran(world)).cloned();
        self.replays.world = last.filter(|_| count >= APART).map_or_else(
            || World {
                quiet: true,
                ..World::default()
            },
            |last| World::clone(&last),
        );
        let used = std::mem::replace(&mut self.replays.used, names.clone());
        loop {
            self.replays.world.turn.clear();
            self.replays.world.version = self.version();
            self.meet(heap, None);
            let ran = self.run_each(sites, heap);
            if !ran && self.replays.world.version == self.version() {
                break;
            }
        }
        self.replays.used.extend(used);
        let mut world = std::mem::take(&mut self.replays.world);
        world.writes = self.writes(&world, heap, common);
        let held: Objs = world.held.values().flatten().copied().collect();
        let cells = world.state.cells.keys().filter_map(|(_, part)| part.name());
        world.sees = self.sees(&held, cells.collect(), common);
        let cells = world.state.cells.iter();
        let own = cells.filter(|((of, _), _)| !self.is_seen(*of, common));
        let own = own.flat_map(|(_, held)| held.keys().copied());
        self.sees_held(&mut world.sees, own, common);
        let world = Rc::new(world);
        self.things.anew.clear();
        self.replays.settled.push(Rc::clone(&world));
        world
    }

    /// All that is done in one of `worlds`, of which none sees another.
    fn beside(&mut self, worlds: Vec<Rc<World>>) -> Rc<World> {
        if let Some((known, world)) = &self.replays.beside
            && known.len() == worlds.len()
            && known
                .iter()
                .zip(&worlds)
                .all(|(one, other)| Rc::ptr_eq(one, other))
        {
            return Rc::clone(world);
        }
        let mut all = World::default();
        for world in &worlds {
            all.state.join(&mut self.things, [world.state.clone()]);
            all.gives |= world.gives;
            all.log.extend(world.log.iter().cloned());
            for (site, events) in &world.events {
                let known = all.events.entry(*site).or_default();
                for (event, places) in events {
                    known.entry(Rc::clone(event)).or_default().extend(places);
                }
            }
            for (site, aged) in &world.aged {
                all.aged.entry(*site).or_default().extend(aged);
            }
        }
        let changed = all.events.values().flat_map(|events| events.keys());
        let changed: Objs = changed.flat_map(|event| event.changed()).collect();
        let sites: BTreeSet<usize> = worlds.iter().flat_map(|world| world.sites()).collect();
        all.state = self.swept(&all.state, &sites, &changed);
        let all = Rc::new(all);
        self.replays.beside = Some((worlds, Rc::clone(&all)));
        all
    }

    /// Notes what the names hold that the literals that run may read.
    fn hold(&self, world: &mut World, at: &Point) {
        for open in &self.replays.open {
            let known = world.held.entry(open.site).or_default();
            for (name, held) in at.heap.names.iter() {
                let is_its = self.replays.used.contains(name) || !open.around.contains_key(name);
                if is_its && !known.has_all(held) {
                    known.extend(held);
                }
            }
        }
    }

    /// Whether the literals at `sites` ran already since anything changed, so
    /// that they do nothing new at `at`.
    fn is_as_left(&self, sites: &[usize], at: &Point) -> bool {
        let world = &self.replays.world;
        let tells = self.reporting && world.events.values().any(|events| !events.is_empty());
        let mut open = self.replays.open.iter().rev();
        !tells
            && open.next().is_some_and(|open| {
                open.told == (world.log.len(), self.building.len())
                    && open.sites == sites
                    && open.left == at.heap
            })
    }

    fn version(&self) -> Version {
        (self.replays.changed, self.rebound.len())
    }

    /// Notes that the literal at `site` does something else than was known: what
    /// may have run it has to run again.
    pub(super) fn does_more(&mut self, site: usize) {
        self.replays.changed = self.replays.changed.saturating_add(1);
        let made = self.functions_at(site);
        let settled = &mut self.replays.settled;
        settled.retain(|world| {
            !world.ran.contains_key(&site) && !made.iter().any(|made| world.state.knows(*made))
        });
    }

    /// Where the literals at `sites` ran from all that things hold in `heap`, as
    /// far as they use its `names`.
    pub(super) fn settled(
        &self,
        sites: &[usize],
        heap: &Heap,
        names: &BTreeSet<String>,
    ) -> Option<Rc<World>> {
        let mut settled = self.replays.settled.iter().rev();
        let world = settled.find(|world| {
            (self.quiet > 0 || !world.quiet)
                && world.version.1 == self.rebound.len()
                && sites.iter().all(|site| world.ran.contains_key(site))
                && world.state.has_all(&self.things, heap, names)
        });
        world.cloned()
    }

    /// Runs those of the literals at `sites` that did not run in this turn, and
    /// may do something new. Answers whether there were any.
    fn run_each(&mut self, sites: &[usize], here: &Heap) -> bool {
        let mut is_any = false;
        while let Some(site) = self.next_to_run(sites) {
            is_any = true;
            let open = self.replays.open.iter();
            let around: Vec<usize> = open.map(|open| open.site).collect();
            let world = &mut self.replays.world;
            let _new = world.turn.insert(site);
            let _before = world.ran.insert(site, world.log.len());
            for open in around {
                let _new = world.inner.entry(open).or_default().insert(site);
            }
            self.run_from_all(site, here);
        }
        is_any
    }

    /// Runs the literal at `site` from all that things may hold. Names that no
    /// literal uses hold what they do `here`.
    fn run_from_all(&mut self, site: usize, here: &Heap) {
        let world = &self.replays.world;
        let mut names = here.names.clone();
        for (name, held) in world.state.names.iter() {
            if here.names.contains_key(name) {
                let _before = names.insert(name.clone(), held.clone());
            }
        }
        let mut at = Point {
            heap: Heap {
                names,
                ..world.state.clone()
            },
            reached: true,
        };
        let quiet = usize::from(world.quiet);
        let (frames, aged) = (self.frames.len(), self.things.anew.len());
        let active = std::mem::take(&mut self.active);
        let was_quiet = std::mem::replace(&mut self.quiet, quiet);
        self.thrown.push((frames, at.clone()));
        self.replays.open.push(Open {
            site,
            tries: self.thrown.len(),
            around: here.names.clone(),
            ..Open::default()
        });
        #[cfg(test)]
        self.work.runs.push(site);
        self.run_often(site, &mut at);
        let open = self.replays.open.pop().unwrap_or_default();
        let events = open
            .events
            .into_iter()
            .map(|(event, places)| (Event::since(event, frames), places))
            .collect();
        self.meet(&at.heap, Some(site));
        if let Some((_, thrown)) = self.thrown.pop() {
            self.meet(&thrown.heap, Some(site));
        }
        self.quiet = was_quiet;
        self.active = active;
        let anew = self.things.anew.split_off(aged);
        self.did(site, events, anew);
    }

    fn run_often(&mut self, site: usize, at: &mut Point) {
        let Some(literal) = self.literals.get(&site).cloned() else {
            return;
        };
        self.age_own(site, at);
        let given = self.unknown(site, literal.params);
        self.building
            .push(Building::of(site, false, self.frames.len()));
        self.replaying.push(site);
        let ways = self.turns(literal.params, &given, literal.body, Runs::Often, at);
        let _done = self.replaying.pop();
        let _own = self.built();
        if let Some(left) = super::alias_flow::ways_of(ways, &mut self.things) {
            *at = left;
        }
    }
}
