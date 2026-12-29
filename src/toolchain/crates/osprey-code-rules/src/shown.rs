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
    /// How many of all these are asked whatever happens.
    direct: u64,
    /// The ones of these that are about the answer itself.
    direct_own: u64,
}

impl Shown {
    fn add(&mut self, own: bool, direct: bool) {
        let count = if own { &mut self.own } else { &mut self.made };
        *count = count.saturating_add(1);
        self.direct = self.direct.saturating_add(u64::from(direct));
        self.direct_own = self.direct_own.saturating_add(u64::from(direct && own));
    }

    const fn all(self) -> u64 {
        self.own.saturating_add(self.made)
    }

    /// Why `self` asks less about the function `name` than `old` did.
    fn less(self, old: Self, name: &str) -> Option<String> {
        if self.own < old.own && self.made > old.made {
            return Some(format!("asked about the answer of the shipped {name} itself, and now about something made from it or from another answer of {name}, which may be right where the answer is wrong. Compare the answer with the right one, written out"));
        }
        let own_hidden = self.own >= old.own && self.direct_own < old.direct_own;
        let hidden = self.all() >= old.all() && self.direct < old.direct;
        (own_hidden || hidden).then(|| format!("asked about the shipped {name} whatever happens, and now under a condition, in a loop that may meet nothing, or in a function that nobody may call. Ask it outside that"))
    }
}

/// Why `after` asks less about a shipped function than `before` did, with as many questions.
pub(crate) fn less<'t>(
    before: (&Names<'t>, &str, &Asked),
    after: (&Names<'t>, &str, &Asked),
) -> Option<String> {
    let [old, new] = [before, after].map(|(names, file, asked)| Tally::of(names, file, asked));
    old.into_iter().find_map(|(name, was)| {
        let is = new.get(name).copied().unwrap_or_default();
        is.less(was, name)
    })
}

/// The questions of a test, by the shipped functions that they are about.
struct Tally<'n, 't> {
    names: &'n Names<'t>,
    found: BTreeMap<&'t str, Shown>,
    /// The functions whose answers stand on both sides of the question that is read.
    itself: BTreeSet<&'t str>,
    /// Whether it is asked whatever happens.
    direct: bool,
}

impl<'n, 't> Tally<'n, 't> {
    fn of(names: &'n Names<'t>, file: &str, asked: &Asked) -> BTreeMap<&'t str, Shown> {
        let mut tally = Self {
            names,
            found: BTreeMap::new(),
            itself: BTreeSet::new(),
            direct: true,
        };
        tally.questions(file, asked, DEPTH);
        tally.found
    }

    fn questions(&mut self, file: &str, asked: &Asked, depth: usize) {
        let outer = self.direct;
        for shows in &asked.shows {
            let shows = without_params(shows, asked);
            self.direct = outer && shows.direct;
            match &shows.through {
                None => self.ask(file, &shows.places, depth),
                Some(name) => self.through(file, (name, &shows), depth),
            }
        }
        self.direct = outer;
    }

    /// The questions that a function of the tests asks, about what it is given and by itself.
    fn through(&mut self, file: &str, (name, shows): (&str, &Shows), depth: usize) {
        let Some((place, helper)) = helper(self.names, file, name) else {
            return;
        };
        let Some(depth) = depth.checked_sub(1) else {
            return;
        };
        let (whole, direct) = handed_over(self.names, (place, helper), shows, depth);
        let outer = self.direct;
        self.direct = outer && direct;
        self.ask(file, &[whole], depth);
        self.direct = outer;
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
                self.found.entry(name).or_default().add(own, self.direct);
            }
            Meaning::Tests(all) => {
                let Some(depth) = depth.checked_sub(1) else {
                    return;
                };
                for (place, helper) in all {
                    for shape in &helper.yields {
                        let shape = shape.only(&|name| !helper.params.contains(name));
                        self.count(place, &shape, own, depth);
                    }
                }
            }
        }
    }
}

/// What a function asks about by itself. Its parameters are what it is given, and no functions of their names.
fn without_params(shows: &Shows, asked: &Asked) -> Shows {
    let own = |name: &String| !asked.params.contains(name);
    Shows {
        places: shows.places.iter().map(|shape| shape.only(&own)).collect(),
        ..shows.clone()
    }
}

/// What the function `inner` of the tests asks about of all that `shows` hands to it, and whether it does so whatever
/// happens.
fn handed_over(
    names: &Names<'_>,
    inner: (&str, &Asked),
    shows: &Shows,
    depth: usize,
) -> (Shape, bool) {
    let places = shows.places.iter().zip(&inner.1.params);
    let asked = places.filter_map(|(shape, param)| {
        let about = asks_about(names, inner, param, depth)?;
        let shape = shape.clone();
        let shape = if about.own { shape } else { shape.mixed() };
        Some((shape, about.direct))
    });
    let (shapes, direct): (Vec<Shape>, Vec<bool>) = asked.unzip();
    (
        Shape::compared(shapes),
        direct.into_iter().all(|direct| direct),
    )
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

/// How a function of the tests asks about what it is given.
#[derive(Debug, Clone, Copy)]
struct About {
    /// About that itself, and not only about something made from it.
    own: bool,
    /// Whatever happens.
    direct: bool,
}

impl About {
    /// Both together. One about the thing itself says more than one about something made from it.
    const fn or(self, other: Self) -> Self {
        match (self.own, other.own) {
            (true, false) => self,
            (false, true) => other,
            (own, _) => Self {
                own,
                direct: self.direct || other.direct,
            },
        }
    }
}

/// How `asked` asks about its parameter `param`; none where it asks nothing about it.
fn asks_about(
    names: &Names<'_>,
    (file, asked): (&str, &Asked),
    param: &str,
    depth: usize,
) -> Option<About> {
    let each = asked.shows.iter().filter_map(|shows| {
        let about = match &shows.through {
            None => itself(shows, param)?,
            Some(name) => hands_on(names, helper(names, file, name)?, (shows, param), depth)?,
        };
        let direct = about.direct && shows.direct;
        Some(About { direct, ..about })
    });
    each.reduce(About::or)
}

/// How a question that the language asks is about `param`.
fn itself(shows: &Shows, param: &str) -> Option<About> {
    let places = shows.places.iter();
    let own = places.filter_map(|shape| holds(shape, param)).max()?;
    Some(About { own, direct: true })
}

/// The same of the function `inner` of the tests, which is given what `shows` says.
fn hands_on(
    names: &Names<'_>,
    inner: (&str, &Asked),
    (shows, param): (&Shows, &str),
    depth: usize,
) -> Option<About> {
    let depth = depth.checked_sub(1)?;
    let places = shows.places.iter().zip(&inner.1.params);
    let asks = places.filter_map(|(shape, own)| {
        let asks = asks_about(names, inner, own, depth)?;
        let own = holds(shape, param)? && asks.own;
        Some(About { own, ..asks })
    });
    asks.reduce(About::or)
}

/// Whether `shape` is the value `name` itself; none where it isn't made from it either.
fn holds(shape: &Shape, name: &str) -> Option<bool> {
    let own = shape.own.contains(name).then_some(true);
    own.or_else(|| shape.clone().names().contains(name).then_some(false))
}
