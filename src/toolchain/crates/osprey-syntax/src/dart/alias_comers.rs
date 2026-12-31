//! Which function literals can come to what another writes
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_apart::Writes;
use super::alias_near::Reach;
use super::alias_scan::Scan;
use super::alias_things::{Obj, Things};
use osprey_ast::fast_hash::FastMap;
use std::collections::BTreeMap;

/// Which literals can come to each thing.
pub(super) struct Comers<'r> {
    things: FastMap<Obj, Vec<usize>>,
    names: BTreeMap<&'r str, Vec<usize>>,
}

impl<'r> Comers<'r> {
    pub(super) fn of(reaches: &'r BTreeMap<usize, Reach>) -> Self {
        let mut comers = Self {
            things: FastMap::default(),
            names: BTreeMap::new(),
        };
        for (site, reach) in reaches {
            for root in &reach.within {
                comers.things.entry(*root).or_default().push(*site);
            }
            for name in &reach.names {
                comers.names.entry(name).or_default().push(*site);
            }
        }
        comers
    }

    /// Links the literal at `site`, which `writes` that, to all that can come to
    /// it. Answers whether one was not linked before.
    pub(super) fn link(&self, site: usize, writes: &Writes, scan: &mut Scan<'_>) -> bool {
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
        for other in self.of_aged(writes, &scan.things) {
            is_new |= links.link(site, other);
        }
        is_new
    }

    /// Those that can come to a thing `writes` makes anew.
    fn of_aged(&self, writes: &Writes, things: &Things) -> Vec<usize> {
        if writes.aged.is_empty() {
            return Vec::new();
        }
        let made = |root: &Obj| things.made_at_any(*root);
        let aged = |root: &Obj| made(root).is_some_and(|made| writes.aged.contains(&made));
        let others = self.things.iter().filter(|(root, _)| aged(root));
        others.flat_map(|(_, others)| others).copied().collect()
    }
}
