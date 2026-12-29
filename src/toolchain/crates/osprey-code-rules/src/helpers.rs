//! [CI-CODE-RULES] The functions that tests ask through, and how much each of them asks. An assertion moved into one of
//! them still counts, and one taken out of it is missed in every test that calls it.

use crate::asked::{Asked, Count};
use crate::flow::{self, Askers, Step};
use crate::limits::{Limit, Numbers};
use crate::reach::is_module;
use crate::{Body, Source};
use std::collections::BTreeMap;

/// How many calls deep a function that asks is followed.
const DEPTH: usize = 6;

/// Functions by their names, each with its file and what it asks.
type Counts<'f> = BTreeMap<&'f str, Vec<(&'f str, Count)>>;

/// The parameters of a function that say how far off an answer may be, by their places, and which are upper limits.
type Places = Vec<(usize, bool)>;

/// The functions that the tests of a package may ask through.
pub(crate) struct Helpers<'f> {
    /// The ones that can fail.
    pub askers: Askers,
    counts: Counts<'f>,
    limited: BTreeMap<(&'f str, &'f str), Places>,
    numbers: BTreeMap<&'f str, &'f Numbers>,
    /// Every function by its file and its name, and whether it does nothing until its answer is awaited.
    later: BTreeMap<(&'f str, &'f str), bool>,
}

fn later<'f>(bodies: &[(&'f str, &'f Body)]) -> BTreeMap<(&'f str, &'f str), bool> {
    let one = |(file, body): &(&'f str, &'f Body)| {
        let waits = body.steps.first() == Some(&Step::Later);
        ((*file, body.name.as_str()), waits)
    };
    bodies.iter().map(one).collect()
}

impl<'f> Helpers<'f> {
    pub(crate) fn of(files: &[(&'f str, &'f Source)]) -> Self {
        let bodies: Vec<(&str, &Body)> = files
            .iter()
            .flat_map(|(file, source)| source.helpers.iter().map(move |body| (*file, body)))
            .collect();
        let askers = flow::askers(&bodies.iter().map(|(_, body)| *body));
        let numbers = files.iter().map(|(file, source)| (*file, &source.numbers));
        let start = Self {
            later: later(&bodies),
            askers,
            counts: Counts::new(),
            limited: BTreeMap::new(),
            numbers: numbers.collect(),
        };
        (0..DEPTH).fold(start, |known, _| known.deeper(&bodies))
    }

    fn deeper(self, bodies: &[(&'f str, &'f Body)]) -> Self {
        let mut counts = Counts::new();
        let limited = self.limiting(bodies);
        for (file, body) in bodies {
            if self.askers.contains(&body.name) {
                let [_, asks] = Asked::by(body, file, &self).asks();
                let asks = if asks.all == 0 { Count::plain(1) } else { asks };
                let own = counts.entry(body.name.as_str()).or_default();
                own.push((*file, asks));
            }
        }
        Self {
            counts,
            limited,
            ..self
        }
    }

    fn limiting(&self, bodies: &[(&'f str, &'f Body)]) -> BTreeMap<(&'f str, &'f str), Places> {
        let one = |(file, body): &(&'f str, &'f Body)| {
            let limits = self.limits(file, &body.steps);
            let places: Places = limits
                .iter()
                .filter_map(|limit| limit.set_by(&body.params))
                .collect();
            (!places.is_empty()).then_some(((*file, body.name.as_str()), places))
        };
        bodies.iter().filter_map(one).collect()
    }

    /// Every limit that the steps of a function of `file` set.
    fn limits(&self, file: &str, steps: &[Step]) -> Vec<Limit> {
        let of = |step: &Step| match step {
            Step::Asks(claim) => claim.limits.clone(),
            Step::Gives(given) => given.limits(self.limited(file, &given.name)),
            Step::When(inner)
            | Step::Closure(inner)
            | Step::Handed(inner)
            | Step::Loop(_, inner) => self.limits(file, inner),
            Step::Either(arms) => arms.iter().flat_map(|arm| self.limits(file, arm)).collect(),
            _ => Vec::new(),
        };
        steps.iter().flat_map(of).collect()
    }

    /// The parameters of the function `called` that are limits: of the one in `file`, or else of the first of its name.
    pub(crate) fn limited<'s>(&'s self, file: &'s str, called: &'s str) -> &'s [(usize, bool)] {
        let name = flow::declared(called);
        let mut others = self.limited.iter().filter(|((_, own), _)| *own == name);
        let known = self.limited.get(&(file, name));
        known
            .or_else(|| others.next().map(|(_, places)| places))
            .map_or(&[], Vec::as_slice)
    }

    /// The number that `name` stands for in `file`, or in the only other file that has one of that name.
    pub(crate) fn number(&self, file: &str, name: &str) -> Option<f64> {
        let own = self.numbers.get(file).and_then(|own| own.get(name));
        let mut others = self.numbers.values().filter_map(|other| other.get(name));
        own.or_else(|| others.next().filter(|_| others.next().is_none()))
            .copied()
    }

    /// Whether the function `called` of `file`, or else some one of its name, does nothing until its answer is awaited.
    pub(crate) fn is_later(&self, file: &str, called: &str) -> bool {
        let name = flow::declared(called);
        let mut others = self.later.iter().filter(|((_, own), _)| *own == name);
        let known = self.later.get(&(file, name)).copied();
        known.unwrap_or_else(|| others.any(|(_, waits)| *waits))
    }

    /// How much the function asks that `file` calls: the one of the module it is called through, or of `file` itself, or
    /// the only one of the package. Where nobody can say which it is, as of a method, the call counts as one question.
    pub(crate) fn count(&self, file: &str, called: &str) -> Count {
        let known = self.counts.get(flow::declared(called));
        let known = known.map_or(&[][..], Vec::as_slice);
        let module = called.rsplit_once("::").map(|(module, _)| module);
        let near = |place: &str| module.map_or(place == file, |name| is_module(place, name));
        let own = known.iter().filter(|(place, _)| near(place));
        match (own.map(|(_, count)| *count).max(), known) {
            (Some(own), _) => own,
            (None, []) => Count::default(),
            (None, [(_, only)]) if !called.starts_with('.') => *only,
            (None, _) => Count::plain(1),
        }
    }
}
