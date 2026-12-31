//! What function literals do where others may run them
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_events::{Event, Written};
use super::alias_heap::{Heap, Names};
use super::alias_replays::World;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Things};
use osprey_ast::fast_hash::FastSet;
use std::collections::BTreeSet;
use std::rc::Rc;

impl Scan<'_> {
    /// Does at `at` what the literals of `world` do, of which those at `sites`
    /// may run there. The one that runs does not run beside itself.
    pub(super) fn do_as(
        &mut self,
        world: &Rc<World>,
        sites: &[usize],
        used: &BTreeSet<String>,
        at: &mut Point,
    ) {
        let anew = self.names_anew(world, sites, used, at);
        let own = self.replaying.last().copied();
        let events = world.events.iter().filter(|(site, _)| Some(**site) != own);
        let events: Vec<_> = events.flat_map(|(_, events)| events).collect();
        let either = names_either(at, &anew, !events.is_empty());
        at.heap.names.extend(anew);
        self.leave(world, at);
        let names = std::mem::replace(&mut at.heap.names, either);
        self.tell_events(world, &events, at);
        at.heap.names = names;
    }

    /// The sites whose things the literals of `world` make anew, but for the
    /// one that runs.
    fn aged_beside(&self, world: &World) -> FastSet<usize> {
        let own = self.replaying.last().copied();
        let others = world.aged.iter().filter(|(site, _)| Some(**site) != own);
        others.flat_map(|(_, aged)| aged).copied().collect()
    }

    /// The sites in the literals at `sites`.
    fn own_of(&self, sites: &[usize]) -> BTreeSet<usize> {
        let literals = sites.iter().filter_map(|site| self.literals.get(site));
        literals.flat_map(|one| one.own.iter().copied()).collect()
    }

    /// The names that hold something else once the literals of `world` ran.
    fn names_anew(
        &mut self,
        world: &World,
        sites: &[usize],
        used: &BTreeSet<String>,
        at: &Point,
    ) -> Vec<(String, Objs)> {
        let (own, others) = (self.own_of(sites), self.aged_beside(world));
        let (is_other, is_own) = (|made| others.contains(&made), |made| own.contains(&made));
        let one = |(name, held): (&String, &Objs)| {
            let left = if used.contains(name) {
                world.state.names.get(name).cloned()
            } else {
                self.aged_held(held, is_other, is_own)
            };
            Some((name.clone(), left.filter(|left| left != held)?))
        };
        at.heap.names.iter().filter_map(one).collect()
    }

    /// Leaves in `at` what things may hold once the literals of `world` ran.
    fn leave(&mut self, world: &World, at: &mut Point) {
        if self.replays.is_running() {
            world.state.cells.index();
            let here = std::mem::take(&mut at.heap);
            at.heap = Heap {
                names: here.names,
                resizing: here.resizing,
                ..world.state.clone()
            };
        } else {
            let others = self.aged_beside(world);
            let aged = |made: usize| others.contains(&made);
            at.heap.beside(&mut self.things, &world.state, aged);
        }
        // What a run leaves where it throws is part of what it leaves.
        self.leave_thrown(world, at);
    }

    fn leave_thrown(&mut self, world: &World, at: &Point) {
        let own_tries = self.replays.open.last().map_or(0, |open| open.tries);
        if self.thrown.len() > own_tries {
            self.may_throw(at);
        }
        if !world.thrown.is_empty() {
            self.threw(&world.thrown, at);
        }
    }

    /// Tells the functions around what `events` change, and refuses what is read
    /// later.
    fn tell_events(&mut self, world: &Rc<World>, events: &[(&Rc<Event>, &Written)], at: &Point) {
        if !events.is_empty() || world.gives {
            self.tell_here();
        }
        let given = world.gives.then(|| self.given_later(at));
        let count = self.building.len();
        self.replays.has_told = self.replays.tells(world, count, given.unwrap_or_default());
        let is_known = self.replays.has_told == count;
        let later = !events.is_empty() && self.refusals().is_some();
        let later = later.then(|| self.later(at));
        self.replays.is_telling = true;
        if !is_known || later.is_some() {
            for (event, places) in events {
                self.tell_again(event, places, is_known, later.as_ref(), at);
            }
        }
        self.replays.is_telling = false;
        self.telling = None;
    }

    /// `held` once the sites that are `aged` made some of it anew, if they did.
    /// Those that a literal has itself always do, but others may not be come to.
    fn aged_held(
        &mut self,
        held: &Objs,
        aged: impl Fn(usize) -> bool,
        is_made: impl Fn(usize) -> bool,
    ) -> Option<Objs> {
        let anew = |things: &Things, obj: &Obj| things.made_at(*obj).filter(|site| aged(*site));
        let mut anew_at = held.iter().map(|obj| anew(&self.things, obj));
        let _first = anew_at.find(Option::is_some)?;
        let mut older = Objs::new();
        for obj in held {
            let site = anew(&self.things, obj);
            older.extend(site.is_none_or(|site| !is_made(site)).then_some(*obj));
            older.extend(site.map(|site| self.things.aged(*obj, site)));
        }
        Some(older)
    }
}

/// The names at `at`, which with `is_changing` may hold what they hold `anew`
/// too: whoever reads later what changes may be told where that runs only.
fn names_either(at: &Point, anew: &[(String, Objs)], is_changing: bool) -> Names {
    let mut either = at.heap.names.clone();
    for (name, left) in anew.iter().filter(|_| is_changing) {
        either.entry(name.clone()).or_default().extend(left);
    }
    either
}
