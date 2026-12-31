//! What function literals change, by what is told of it
//! ([FLAVOR-DART-COLLECTION-ALIASES]). The same changes are told at every call
//! that code elsewhere may see, so which of them are alike is found out once,
//! and not again at each of those (#973, #1034).
use super::alias_events::{Event, Told, Written};
use super::alias_scan::Scan;
use osprey_ast::fast_hash::FastMap;
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::ops::Deref;
use std::rc::Rc;

/// Changes, and where each is written.
pub(super) type Events = FastMap<Rc<Event>, Written>;

/// What each of some literals changes, by its site.
#[derive(Clone, Default)]
pub(super) struct Changes {
    all: BTreeMap<usize, Events>,
    /// Which of them are alike, once that was asked.
    kinds: OnceCell<Rc<Kinds>>,
}

/// A change that the literal at `site` makes. Those of one `kind` are alike but
/// for where they are written and what makes them.
pub(super) struct Doing {
    pub(super) site: usize,
    pub(super) event: Rc<Event>,
    pub(super) kind: usize,
}

/// Changes in the order they are told in.
#[derive(Default)]
pub(super) struct Kinds {
    pub(super) doings: Vec<Doing>,
    /// How many kinds there are.
    pub(super) count: usize,
}

impl Deref for Changes {
    type Target = BTreeMap<usize, Events>;

    fn deref(&self) -> &Self::Target {
        &self.all
    }
}

impl Changes {
    /// Notes that the literal at `site` makes the change `event` at `places`.
    pub(super) fn note(&mut self, site: usize, event: &Rc<Event>, places: &Written) {
        let events = self.all.entry(site).or_default();
        if let Some(known) = events.get_mut(event) {
            known.extend(places);
            return;
        }
        let _none = events.insert(Rc::clone(event), places.clone());
        self.kinds = OnceCell::new();
    }

    /// Adds the changes of `other`, whose kinds stay known if there were none.
    pub(super) fn add(&mut self, other: &Self) {
        if self.all.is_empty() {
            self.clone_from(other);
            return;
        }
        for (site, events) in &other.all {
            for (event, places) in events {
                self.note(*site, event, places);
            }
        }
    }

    fn kinds(&self) -> &Rc<Kinds> {
        self.kinds.get_or_init(|| Rc::new(Kinds::of(&self.all)))
    }

    /// How many changes the next question for their kinds compares.
    #[cfg(test)]
    fn uncompared(&self) -> usize {
        let is_known = self.kinds.get().is_some();
        let all = self.all.values().map(FastMap::len);
        if is_known {
            0
        } else {
            all.sum()
        }
    }

    /// Where the change `doing` is written.
    pub(super) fn places(&self, doing: &Doing) -> Option<&Written> {
        self.all.get(&doing.site)?.get(&doing.event)
    }
}

impl Scan<'_> {
    /// Which of `changes` are alike.
    pub(super) fn kinds_of(&mut self, changes: &Changes) -> Rc<Kinds> {
        #[cfg(test)]
        {
            self.memo.work.compared += changes.uncompared();
        }
        Rc::clone(changes.kinds())
    }
}

impl Kinds {
    fn of(all: &BTreeMap<usize, Events>) -> Self {
        let mut known: FastMap<Told<'_>, usize> = FastMap::default();
        let events = all.iter();
        let events = events.flat_map(|(site, events)| events.keys().map(|event| (*site, event)));
        let doings = events.map(|(site, event)| {
            let next = known.len();
            Doing {
                site,
                event: Rc::clone(event),
                kind: *known.entry(event.told()).or_insert(next),
            }
        });
        let doings = doings.collect();
        Self {
            doings,
            count: known.len(),
        }
    }
}
