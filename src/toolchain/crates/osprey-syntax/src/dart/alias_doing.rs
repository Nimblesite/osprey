//! What function literals do where others may run them
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_events::{Event, Written};
use super::alias_heap::Heap;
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
        // Whoever reads later what they change may be told where they run only.
        let mut either = at.heap.names.clone();
        if !events.is_empty() {
            for (name, left) in &anew {
                either.entry(name.clone()).or_default().extend(left);
            }
        }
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

    /// The names that hold something else once the literals of `world` ran.
    fn names_anew(
        &mut self,
        world: &World,
        sites: &[usize],
        used: &BTreeSet<String>,
        at: &Point,
    ) -> Vec<(String, Objs)> {
        let literals = sites.iter().filter_map(|site| self.literals.get(site));
        let literals: Vec<_> = literals.cloned().collect();
        let others = self.aged_beside(world);
        let aged = |made: usize| others.contains(&made);
        let is_made = |made: usize| literals.iter().any(|one| one.own.contains(&made));
        let mut anew = Vec::new();
        for (name, held) in at.heap.names.iter() {
            let left = if used.contains(name) {
                world.state.names.get(name).cloned()
            } else {
                self.aged_held(held, aged, is_made)
            };
            anew.extend(
                left.filter(|left| left != held)
                    .map(|left| (name.clone(), left)),
            );
        }
        anew
    }

    /// Leaves in `at` what things may hold once the literals of `world` ran.
    fn leave(&mut self, world: &World, at: &mut Point) {
        if self.replays.is_running() {
            world.state.cells.index();
            let names = std::mem::take(&mut at.heap.names);
            at.heap = Heap {
                names,
                ..world.state.clone()
            };
        } else {
            let others = self.aged_beside(world);
            let aged = |made: usize| others.contains(&made);
            at.heap.beside(&mut self.things, &world.state, aged);
        }
        // What a run leaves where it throws is part of what it leaves.
        let own_tries = self.replays.open.last().map_or(0, |open| open.tries);
        if self.thrown.len() > own_tries {
            self.may_throw(at);
        }
    }

    /// Tells the functions around what `events` change, and refuses what is read
    /// later.
    fn tell_events(&mut self, world: &Rc<World>, events: &[(&Rc<Event>, &Written)], at: &Point) {
        if !events.is_empty() || world.gives {
            self.tell_here();
        }
        let given = if world.gives {
            self.given_later(at)
        } else {
            Vec::new()
        };
        let count = self.building.len();
        self.replays.has_told = self.replays.tells(world, count, given);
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
            if site.is_none_or(|site| !is_made(site)) {
                let _new = older.insert(*obj);
            }
            if let Some(site) = site {
                let _new = older.insert(self.things.aged(*obj, site));
            }
        }
        Some(older)
    }
}
