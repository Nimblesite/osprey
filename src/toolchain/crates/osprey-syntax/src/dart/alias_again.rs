//! When a function literal that ran beside others has to run again
//! ([FLAVOR-DART-COLLECTION-ALIASES]): when something became new that it can
//! come to. Anything else does not change what it does.
use super::alias_apart::{Sees, Writes};
use super::alias_events::{Event, Written};
use super::alias_heap::Heap;
use super::alias_literals::Runs;
use super::alias_near::{Near, Reach};
use super::alias_replays::World;
use super::alias_scan::{Building, Point, Scan};
use super::alias_things::Objs;
use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::rc::Rc;

/// Which literals something is news for.
#[derive(Default)]
enum Whom {
    #[default]
    All,
    One(usize),
}

/// Something that was not known of a world before.
#[derive(Default)]
pub(super) struct News {
    /// The literal that did it, if one did.
    by: Option<usize>,
    to: Whom,
    /// Whether it matters to all, whatever they can come to.
    is_all: bool,
    writes: Writes,
}

/// What a literal can come to where it starts, and where others may run.
struct Comes {
    start: Reach,
    reach: Reach,
    sees: Sees,
}

impl Scan<'_> {
    /// Runs the literal at `site`, any number of times, from what it may be given.
    pub(super) fn run_often(&mut self, site: usize, at: &mut Point) {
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

    /// The first of `sites` that did not run since anything became new that
    /// matters to it, but for those that ran in this turn.
    pub(super) fn next_to_run(&mut self, sites: &[usize]) -> Option<usize> {
        let mut world = std::mem::take(&mut self.replays.world);
        let state = world.state.clone();
        let near = OnceCell::new();
        let mut next = None;
        for site in sites.iter().filter(|site| !world.turn.contains(site)) {
            let near =
                || near.get_or_init(|| Near::of(&state, &self.things, &world.sites().collect()));
            if self.has_news(&world, *site, near) {
                next = Some(*site);
                break;
            }
            // What does not matter to it now is not news to it any more.
            let _before = world.ran.insert(*site, world.log.len());
        }
        self.replays.world = world;
        next
    }

    /// Whether the literal at `site` did not run since something became new in
    /// `world` that matters to it.
    fn has_news<'n>(
        &self,
        world: &World,
        site: usize,
        near: impl FnOnce() -> &'n Near<'n>,
    ) -> bool {
        let Some(ran) = world.ran.get(&site) else {
            return true;
        };
        let news = world.log.get(*ran..).unwrap_or(&[]);
        if news.is_empty() {
            return false;
        }
        let comes = self.comes(world, near(), site);
        news.iter().any(|news| self.matters(news, site, &comes))
    }

    fn matters(&self, news: &News, site: usize, comes: &Comes) -> bool {
        if news.is_all {
            return true;
        }
        if matches!(news.to, Whom::One(to) if to != site) {
            return false;
        }
        if news.by == Some(site) {
            return self.is_met(&comes.start, &news.writes);
        }
        self.is_met(&comes.reach, &news.writes) || comes.sees.meets(&news.writes)
    }

    /// What the literal at `site` can come to from what `world` says, where
    /// things are `near` each other.
    fn comes(&self, world: &World, near: &Near<'_>, site: usize) -> Comes {
        let start = self.reach(near, site);
        let mut reach = start.clone();
        for inner in world.inner.get(&site).into_iter().flatten() {
            reach.add(&self.reach(near, *inner));
        }
        let none = Objs::new();
        let held = world.held.get(&site).unwrap_or(&none);
        reach.add(&self.reach_held(near, held));
        let mut sees = self.sees(held, near.fields_in(&reach.within), &near.common);
        let held = near.held_in_all(&reach.within);
        self.sees_held(&mut sees, held, &near.common);
        Comes { start, reach, sees }
    }

    /// Notes that a literal may run where things hold what `heap` says. The
    /// literal `by` left them so, if one did.
    pub(super) fn meet(&mut self, heap: &Heap, by: Option<usize>) {
        let quiet = self.quiet > 0;
        let world = &mut self.replays.world;
        let names = &self.replays.used;
        let is_all = world.log.is_empty() || world.quiet && !quiet;
        if !is_all && world.state.has_all(&self.things, heap, names) {
            return;
        }
        world.quiet &= quiet;
        let mut other = heap.clone();
        other.names.retain(|name, _| names.contains(name));
        let writes = self.widen(other);
        self.replays.world.log.push(Rc::new(News {
            by,
            is_all,
            writes,
            to: Whom::All,
        }));
    }

    /// Adds what things hold in `other` to where literals may run, and answers
    /// what is new.
    fn widen(&mut self, other: Heap) -> Writes {
        let state = &mut self.replays.world.state;
        let before = state.clone();
        state.join(&mut self.things, [other]);
        let after = state.clone();
        let mut writes = Writes::default();
        self.wrote_between(&mut writes, &before, &after);
        writes
    }

    /// Notes that the literal at `site` made changes, and things `anew`.
    pub(super) fn did(&mut self, site: usize, events: Vec<(Rc<Event>, Written)>, anew: Vec<usize>) {
        let mut world = std::mem::take(&mut self.replays.world);
        for (event, places) in events {
            self.note_event(&mut world, site, &event, places);
        }
        let aged = world.aged.entry(site).or_default();
        let anew: BTreeSet<usize> = anew.into_iter().filter(|made| aged.insert(*made)).collect();
        if !anew.is_empty() {
            world.log.push(Rc::new(News {
                by: Some(site),
                writes: Writes::making(anew),
                ..News::default()
            }));
        }
        self.replays.world = world;
    }

    /// Notes in `world` that the literal at `site` made `event`.
    fn note_event(&self, world: &mut World, site: usize, event: &Rc<Event>, places: Written) {
        world.gives |= event.is_of_given(&self.things);
        let to = self.is_news(world, site, event, &places);
        let known = world.events.entry(site).or_default();
        known.entry(Rc::clone(event)).or_default().extend(places);
        if let Some(to) = to {
            let writes = self.event_writes(event, &world.state);
            world.log.push(Rc::new(News {
                by: Some(site),
                to,
                is_all: false,
                writes,
            }));
        }
    }

    /// Whether it is news that the literal at `site` does `event` at `places`,
    /// and for which one if only for one: a literal is told what others do.
    fn is_news(
        &self,
        world: &World,
        site: usize,
        event: &Rc<Event>,
        places: &Written,
    ) -> Option<Whom> {
        let doing = who_does(world, event);
        let own = doing.iter().find(|(other, _)| *other == site);
        let is_place_known = own.is_some_and(|(_, written)| written.is_superset(places));
        // Where it is written matters only to a refusal.
        if self.replays.refused.contains(event) && !is_place_known {
            return Some(Whom::All);
        }
        match doing.as_slice() {
            [] => Some(Whom::All),
            [(other, _)] if own.is_none() => Some(Whom::One(*other)),
            _ => None,
        }
    }
}

/// The literals of `world` that do `event`, each with where.
fn who_does<'w>(world: &'w World, event: &Rc<Event>) -> Vec<(usize, &'w Written)> {
    let doing = world.events.iter();
    let doing = doing.filter_map(|(site, events)| Some((*site, events.get(event)?)));
    doing.collect()
}
