//! [CI-CODE-RULES] A test that asked about the answer of a shipped function itself still does: `check(9) == 10` may not
//! become `check(9).map(|_| 10) == 10`, which holds whatever `check` answers.

use crate::asked::Asked;
use crate::flow::Names as Known;
use crate::reach::{Meaning, Names};
use crate::shape::{Shape, Shows};
use std::collections::{BTreeMap, BTreeSet};

/// How many functions of the tests deep a question is followed.
const DEPTH: usize = 4;

/// How many questions are about the answer of a function itself, and how many about something made from it, or compare
/// it with another answer of the same function.
#[derive(Debug, Clone, Copy, Default)]
struct Shown {
    own: u64,
    made: u64,
}

impl Shown {
    fn add(&mut self, own: bool) {
        let count = if own { &mut self.own } else { &mut self.made };
        *count = count.saturating_add(1);
    }
}

/// The shipped function that `now` asks less about than `old` did, and more about what is made from its answer.
pub(crate) fn wrapped<'t>(
    before: (&Names<'t>, &str, &Asked),
    after: (&Names<'t>, &str, &Asked),
) -> Option<&'t str> {
    let [old, new] = [before, after].map(|(names, file, asked)| Tally::of(names, file, asked));
    old.into_iter().find_map(|(name, was)| {
        let is = new.get(name).copied().unwrap_or_default();
        (is.own < was.own && is.made > was.made).then_some(name)
    })
}

/// The questions of a test, by the shipped functions that they are about.
struct Tally<'n, 't> {
    names: &'n Names<'t>,
    found: BTreeMap<&'t str, Shown>,
    /// The functions whose answers stand on both sides of the question that is read.
    itself: BTreeSet<&'t str>,
}

impl<'n, 't> Tally<'n, 't> {
    fn of(names: &'n Names<'t>, file: &str, asked: &Asked) -> BTreeMap<&'t str, Shown> {
        let mut tally = Self {
            names,
            found: BTreeMap::new(),
            itself: BTreeSet::new(),
        };
        tally.questions(file, asked, DEPTH);
        tally.found
    }

    fn questions(&mut self, file: &str, asked: &Asked, depth: usize) {
        for shows in &asked.shows {
            match &shows.through {
                None => self.ask(file, &shows.places, depth),
                Some(name) => self.through(file, (name, shows), depth),
            }
        }
    }

    /// The questions that a function of the tests asks, about what it is given and by itself.
    fn through(&mut self, file: &str, (name, shows): (&str, &Shows), depth: usize) {
        let Some((place, helper)) = helper(self.names, file, name) else {
            return;
        };
        let Some(depth) = depth.checked_sub(1) else {
            return;
        };
        let places = shows.places.iter().zip(&helper.params);
        let asked = places.filter_map(|(shape, param)| {
            let own = asks_about(self.names, (place, helper), param, depth)?;
            let shape = shape.clone();
            Some(if own { shape } else { shape.mixed() })
        });
        let whole = Shape::compared(asked.collect());
        self.ask(file, &[whole], depth);
        self.questions(place, helper, depth);
    }

    /// Counts a question about each of `places`.
    fn ask(&mut self, file: &str, places: &[Shape], depth: usize) {
        for shape in places {
            let pairs = shape.against.iter().flat_map(|sides| {
                let [one, other] = sides
                    .each_ref()
                    .map(|names| behind(self.names, file, names, depth));
                one.intersection(&other).copied().collect::<Vec<_>>()
            });
            self.itself = pairs.collect();
            self.count(file, shape, true, depth);
        }
    }

    /// Counts a question about `shape`, or where it isn't `own` about something made from that.
    fn count(&mut self, file: &str, shape: &Shape, own: bool, depth: usize) {
        for name in &shape.own {
            self.one(file, name, own, depth);
        }
        let own_names = &shape.own;
        let mixed = shape.clone().mixed().made;
        for name in mixed
            .difference(own_names)
            .chain(shape.made.intersection(own_names))
        {
            self.one(file, name, false, depth);
        }
    }

    fn one(&mut self, file: &str, name: &str, own: bool, depth: usize) {
        match self.names.meaning(file, name) {
            Meaning::Shipped(name) => {
                let own = own && !self.itself.contains(name);
                self.found.entry(name).or_default().add(own);
            }
            Meaning::Tests(all) => {
                let Some(depth) = depth.checked_sub(1) else {
                    return;
                };
                for (place, helper) in all {
                    for shape in &helper.yields {
                        self.count(place, shape, own, depth);
                    }
                }
            }
        }
    }
}

/// The shipped functions whose answers a value of `names` is or is made from.
fn behind<'t>(names: &Names<'t>, file: &str, own: &Known, depth: usize) -> BTreeSet<&'t str> {
    let of = |name: &String| match names.meaning(file, name) {
        Meaning::Shipped(name) => BTreeSet::from([name]),
        Meaning::Tests(all) => {
            let depth = depth.checked_sub(1);
            let yields = all.iter().flat_map(|(place, asked)| {
                let inner = asked.yields.iter().map(|shape| (*place, shape.clone()));
                inner.collect::<Vec<_>>()
            });
            let deeper = yields
                .filter_map(|(place, shape)| Some(behind(names, place, &shape.names(), depth?)));
            deeper.flatten().collect()
        }
    };
    own.iter().flat_map(of).collect()
}

/// The function of the tests that `name` means in `file`.
fn helper<'t>(names: &Names<'t>, file: &str, name: &str) -> Option<(&'t str, &'t Asked)> {
    match names.meaning(file, name) {
        Meaning::Shipped(_) => None,
        Meaning::Tests(all) => all.first().copied(),
    }
}

/// Whether `asked` asks about its parameter `param` itself, or only about something made from it; none where it asks
/// nothing about it.
fn asks_about(
    names: &Names<'_>,
    (file, asked): (&str, &Asked),
    param: &str,
    depth: usize,
) -> Option<bool> {
    let each = asked.shows.iter().filter_map(|shows| match &shows.through {
        None => shows
            .places
            .iter()
            .filter_map(|shape| holds(shape, param))
            .max(),
        Some(name) => hands_on(names, helper(names, file, name)?, (shows, param), depth),
    });
    each.max()
}

/// The same of the function `inner` of the tests, which is given what `shows` says.
fn hands_on(
    names: &Names<'_>,
    inner: (&str, &Asked),
    (shows, param): (&Shows, &str),
    depth: usize,
) -> Option<bool> {
    let depth = depth.checked_sub(1)?;
    let places = shows.places.iter().zip(&inner.1.params);
    let asks = places.filter_map(|(shape, own)| {
        let asks = asks_about(names, inner, own, depth)?;
        Some(holds(shape, param)? && asks)
    });
    asks.max()
}

/// Whether `shape` is the value `name` itself; none where it isn't made from it either.
fn holds(shape: &Shape, name: &str) -> Option<bool> {
    let own = shape.own.contains(name).then_some(true);
    own.or_else(|| shape.clone().names().contains(name).then_some(false))
}
