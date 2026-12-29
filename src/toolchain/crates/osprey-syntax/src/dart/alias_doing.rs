//! What function literals do where others may run them
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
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
        let own = self.replaying.last().copied();
        let literals = sites.iter().filter_map(|site| self.literals.get(site));
        let literals: Vec<_> = literals.cloned().collect();
        let others = world.aged.iter().filter(|(site, _)| Some(**site) != own);
        let others: FastSet<usize> = others.flat_map(|(_, aged)| aged).copied().collect();
        let aged = |made: usize| others.contains(&made);
        let is_made = |made: usize| literals.iter().any(|one| one.own.contains(&made));
        let mut anew = Vec::new();
        for (name, held) in at.heap.names.iter() {
            let left = if used.contains(name) {
                world.state.names.get(name).cloned()
            } else {
                self.aged_held(held, &aged, &is_made)
            };
            anew.extend(
                left.filter(|left| left != held)
                    .map(|left| (name.clone(), left)),
            );
        }
        let events = world.events.iter().filter(|(site, _)| Some(**site) != own);
        let mut events = events.flat_map(|(_, events)| events).peekable();
        // Whoever reads later what they change may be told where they run only.
        let mut either = at.heap.names.clone();
        if events.peek().is_some() {
            for (name, left) in &anew {
                either.entry(name.clone()).or_default().extend(left);
            }
        }
        for (name, left) in anew {
            let _before = at.heap.names.insert(name, left);
        }
        if self.replays.is_running() {
            world.state.cells.index();
            let names = std::mem::take(&mut at.heap.names);
            at.heap = Heap {
                names,
                ..world.state.clone()
            };
        } else {
            at.heap.beside(&mut self.things, &world.state, &aged);
        }
        // What a run leaves where it throws is part of what it leaves.
        let own_tries = self.replays.open.last().map_or(0, |open| open.tries);
        if self.thrown.len() > own_tries {
            self.may_throw(at);
        }
        let names = std::mem::replace(&mut at.heap.names, either);
        if events.peek().is_some() || world.gives {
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
        let later = events.peek().is_some() && self.refusals().is_some();
        let later = later.then(|| self.later(at));
        self.replays.is_telling = true;
        if !is_known || later.is_some() {
            for (event, places) in events {
                self.tell_again(event, places, is_known, later.as_ref(), at);
            }
        }
        self.replays.is_telling = false;
        self.telling = None;
        at.heap.names = names;
    }

    /// `held` once the sites that are `aged` made some of it anew, if they did.
    /// Those that a literal has itself always do, but others may not be come to.
    fn aged_held(
        &mut self,
        held: &Objs,
        aged: impl Fn(usize) -> bool,
        is_made: impl Fn(usize) -> bool,
    ) -> Option<Objs> {
        let anew = |things: &Things, obj: &Obj| {
            let site = things.made_at(*obj);
            site.filter(|site| aged(*site))
        };
        if !held.iter().any(|obj| anew(&self.things, obj).is_some()) {
            return None;
        }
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
