//! What functions do to things, for whoever is told of it later
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_caches::Cache;
use super::alias_scan::{Building, Change};
use super::alias_things::{Obj, Objs, Thing, Things};
use super::alias_told::{By, Cell, Place};
use std::collections::BTreeSet;
use std::rc::Rc;

/// What made a change, for whoever is told of it later.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Cause {
    Write {
        base: String,
        sure: bool,
    },
    Call {
        function: String,
        sure: bool,
        cache: Option<(String, usize)>,
    },
    Other,
}

impl Cause {
    pub(super) fn of(by: By<'_>) -> Self {
        match by {
            By::Write { base, sure } => Self::Write {
                base: base.to_owned(),
                sure,
            },
            By::Call {
                function,
                sure,
                cache,
            } => Self::Call {
                function: function.to_owned(),
                sure,
                cache: cache.map(Cache::parts).map(owned),
            },
            By::Other => Self::Other,
        }
    }

    pub(super) fn by(&self) -> By<'_> {
        match self {
            Self::Write { base, sure } => By::Write { base, sure: *sure },
            Self::Call {
                function,
                sure,
                cache,
            } => By::Call {
                function,
                sure: *sure,
                cache: cache
                    .as_ref()
                    .map(|(function, map)| Cache::new(function, *map)),
            },
            Self::Other => By::Other,
        }
    }

    /// Whether whoever calls the function has to know.
    fn is_told(&self) -> bool {
        !matches!(self, Self::Write { sure: false, .. })
    }
}

fn owned((function, map): (&str, usize)) -> (String, usize) {
    (function.to_owned(), map)
}

/// What is told of an event, but for where it is written and what makes it.
#[derive(PartialEq, Eq, Hash)]
pub(super) enum Told<'e> {
    Change(Changing<'e>),
    Apart(&'e [Obj], &'e Objs),
}

/// Whether a change is told, what changes, which frame declares its name, where
/// that is, and what it is in.
type Changing<'e> = (bool, Obj, Option<usize>, &'e Place, &'e Objs);

/// The lines and columns where an event is written.
pub(super) type Written = BTreeSet<(u32, u32)>;

/// What a function does to things, as its summary has it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Event {
    Change {
        obj: Obj,
        /// What it is in.
        above: Objs,
        place: Place,
        /// What is read later, if `obj` is given.
        apart: Objs,
        /// Which of the frames around declares the name of `place`.
        declared: Option<usize>,
        cause: Cause,
    },
    /// The first are changed, and the second read later.
    Apart(Vec<Obj>, Objs),
}

impl Event {
    /// Whether it changes what a function is given.
    pub(super) fn is_of_given(&self, things: &Things) -> bool {
        matches!(self, Self::Change { obj, .. } if things.is_given(*obj))
    }

    pub(super) fn told(&self) -> Told<'_> {
        match self {
            Self::Change {
                obj,
                above,
                place,
                declared,
                cause,
                ..
            } => Told::Change((cause.is_told(), *obj, *declared, place, above)),
            Self::Apart(given, read) => Told::Apart(given, read),
        }
    }

    /// The event for whoever has only the first `frames`.
    pub(super) fn since(event: Rc<Self>, frames: usize) -> Rc<Self> {
        let mut event = event;
        if let Self::Change {
            declared: Some(declared),
            ..
        } = &*event
            && *declared >= frames
            && *declared != usize::MAX
            && let Self::Change { declared, .. } = Rc::make_mut(&mut event)
        {
            *declared = Some(usize::MAX);
        }
        event
    }
}

impl Building {
    pub(super) fn hear(&mut self, event: &Event, things: &Things) {
        match event {
            Event::Change { cause, .. } if !cause.is_told() => {}
            Event::Change { obj, apart, .. } => {
                self.hear_change(event, things);
                if !apart.is_empty() {
                    let known = self.summary.apart.entry(*obj).or_default();
                    known.union_with(apart);
                }
            }
            Event::Apart(given, read) => self.hear_apart(given, read),
        }
    }

    /// Notes that what is `read` later was changed as one of `given`.
    fn hear_apart(&mut self, given: &[Obj], read: &Objs) {
        if read.is_empty() {
            return;
        }
        for one in given {
            let known = self.summary.apart.entry(*one).or_default();
            known.union_with(read);
        }
    }

    fn hear_change(&mut self, event: &Event, things: &Things) {
        let Told::Change((_, obj, declared, place, above)) = event.told() else {
            return;
        };
        let is_own = declared.is_some_and(|declared| declared >= self.outer);
        self.changed(obj, place, is_own, things);
        if self.by_name {
            let scope = self.scope;
            let is_its =
                |param: &&Obj| matches!(things.get(**param), Thing::Param(of, _) if *of == scope);
            let given = things.is_given(obj);
            let params = above.iter().filter(is_its);
            let lost = params.map(|param| Change::Lost(if given { obj } else { *param }));
            self.summary.changes.extend(lost);
        }
    }

    /// Notes that `obj` changes through `place`, a local here if `is_own`.
    fn changed(&mut self, obj: Obj, place: &Place, is_own: bool, things: &Things) {
        let literal = self.scope != 0;
        let changes = &mut self.summary.changes;
        match &place.cell {
            Cell::Field(holders, field) => {
                let known = holders.iter();
                let known = known.filter(|of| literal || things.is_given(**of));
                changes.extend(known.map(|of| Change::In(obj, *of, field.clone())));
            }
            Cell::Name(name) if literal && !is_own => {
                let _new = changes.insert(Change::Name(name.clone(), place.inside));
            }
            Cell::Nowhere if literal => {
                let _new = changes.insert(Change::Lost(obj));
            }
            _ => {}
        }
    }
}

impl Event {
    /// The things it changes, and those it does that through.
    pub(super) fn changed(&self) -> Vec<Obj> {
        match self {
            Self::Change { obj, place, .. } => std::iter::once(*obj)
                .chain(place.objs.iter().copied())
                .collect(),
            Self::Apart(given, _) => given.clone(),
        }
    }
}
