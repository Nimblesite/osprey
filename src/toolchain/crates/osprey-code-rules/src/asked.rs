//! [CI-CODE-RULES] How much a test asks, and what it runs to ask it.

use crate::flow::{bare, can_fail, declared, may_leave, owned, paths, Askers, Claim, Step};
use crate::helpers::Helpers;
use crate::limits::{Given, Limit, Limits};
use crate::{Body, Source};
use std::collections::{BTreeMap, BTreeSet};

/// How many things are asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Count {
    /// All of them.
    pub all: u64,
    /// The ones that pin a value down.
    pub exact: u64,
    /// The ones that are asked whatever happens: under no condition, and in no loop that may meet nothing.
    pub sure: u64,
}

impl Count {
    /// So many questions that pin nothing down.
    pub(crate) const fn plain(all: u64) -> Self {
        Self {
            all,
            exact: 0,
            sure: all,
        }
    }

    /// Both together, the other one `times` over.
    pub(crate) fn plus(self, other: Self, times: u64) -> Self {
        self.zip(other, |a, b| a.saturating_add(b.saturating_mul(times)))
    }

    /// What is left without the ones that are `free`.
    pub(crate) fn less(self, free: Self) -> Self {
        self.zip(free, u64::saturating_sub)
    }

    fn zip(self, other: Self, with: impl Fn(u64, u64) -> u64) -> Self {
        Self {
            all: with(self.all, other.all),
            exact: with(self.exact, other.exact),
            sure: with(self.sure, other.sure),
        }
    }

    /// The same, asked in a place that may not be reached unless it is `sure`.
    fn when(self, sure: bool) -> Self {
        Self {
            sure: if sure { self.sure } else { 0 },
            ..self
        }
    }

    /// Whether it is as much as `other` in every way.
    pub(crate) fn holds(self, other: Self) -> bool {
        self.all >= other.all && self.exact >= other.exact && self.sure >= other.sure
    }
}

/// How often a function that asks is called, and what these calls ask in all.
pub(crate) type Calls = [Count; 2];

/// Where a step stands: how many times over it runs, and whether it does so whatever happens.
#[derive(Clone, Copy)]
struct Place {
    times: u64,
    sure: bool,
}

impl Place {
    /// A place inside it that may not be reached unless it is `sure`.
    const fn inside(self, sure: bool) -> Self {
        Self {
            sure: self.sure && sure,
            ..self
        }
    }
}

/// How much a test asks: each claim once, with the cases it is asked for, and what the functions that it calls ask.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Asked {
    claims: BTreeMap<u64, Count>,
    /// The names in each claim.
    names: BTreeMap<u64, BTreeSet<String>>,
    /// The functions that it asks through, each with how often it calls it and what that asks in all.
    through: BTreeMap<String, Calls>,
    uses: BTreeSet<String>,
    /// The functions that it calls by a name of their own or of a module, that name included.
    runs: BTreeSet<String>,
    /// How far off each answer may be.
    pub limits: Limits,
    /// The hashes of all that it says, what it hands to the functions that ask for it included.
    pub said: BTreeSet<u64>,
}

impl Asked {
    /// What a function of `file` asks.
    pub(crate) fn by(body: &Body, file: &str, helpers: &Helpers<'_>) -> Self {
        let Body { steps, params, .. } = body;
        let mut asked = Self::default();
        let reader = Reader {
            file,
            helpers,
            params,
        };
        let start = Place {
            times: 1,
            sure: true,
        };
        reader.read(&mut asked, steps, start);
        let own = owned(steps);
        let of_file = |name: &String| !name.starts_with('.') && !own.contains(name);
        let paths = paths(steps);
        asked.uses = paths.iter().map(|path| bare(path).to_owned()).collect();
        asked.runs = paths.into_iter().filter(of_file).collect();
        asked
    }

    /// Takes in what the names of its claims stand for in its file, and the functions that it calls by other names.
    pub(crate) fn know(&mut self, source: &Source) {
        for names in self.names.values_mut() {
            let known = names.iter().filter_map(|name| source.values.get(name));
            let more: BTreeSet<String> = known.flatten().cloned().collect();
            names.extend(more);
        }
        let real = |name: &String| source.aliases.get(name).unwrap_or(name).clone();
        self.runs = self.runs.iter().map(real).collect();
    }

    fn claim(&mut self, claim: &Claim, place: Place) {
        drop(self.names.insert(claim.text, claim.names.clone()));
        let _new = self.said.insert(claim.text);
        let known = self.claims.entry(claim.text).or_default();
        known.exact = u64::from(claim.exact);
        known.all = known.all.max(place.times);
        known.sure = known.sure.max(if place.sure { place.times } else { 0 });
    }

    fn call(&mut self, name: &str, calls: Calls, times: u64) {
        let [_, asks] = calls;
        if asks.all > 0 {
            let known = self.through.entry(name.to_owned()).or_default();
            let sums = known.iter_mut().zip(calls);
            sums.for_each(|(sum, more)| *sum = sum.plus(more, times));
        }
    }

    /// Adds what another test of the same name asks.
    pub(crate) fn add(&mut self, other: &Self) {
        for (name, calls) in &other.through {
            self.call(name, *calls, 1);
        }
        self.claims.extend(&other.claims);
        self.names.extend(other.names.clone());
        self.uses.extend(other.uses.iter().cloned());
        self.runs.extend(other.runs.iter().cloned());
        for (key, limits) in &other.limits {
            self.limits.entry(*key).or_default().extend(limits);
        }
        self.said.extend(&other.said);
    }

    /// The names of the functions it calls.
    pub(crate) fn uses(&self) -> impl Iterator<Item = &str> {
        self.uses.iter().map(String::as_str)
    }

    /// The functions that it calls by a name of their own or of a module, that name included.
    pub(crate) fn runs(&self) -> impl Iterator<Item = &str> {
        self.runs.iter().map(String::as_str)
    }

    /// How much it asks by itself, where a call of a function that asks is one question, and how much together with the
    /// functions that it calls.
    pub(crate) fn asks(&self) -> [Count; 2] {
        self.about(&|_| true, &|_, calls| calls)
    }

    /// The same, of the questions that hold a name for which `subject` is true, and what `through` says of the calls of
    /// each function that asks: how many there are, and what they ask in all.
    pub(crate) fn about(
        &self,
        subject: &dyn Fn(&str) -> bool,
        through: &dyn Fn(&str, Calls) -> [Count; 2],
    ) -> [Count; 2] {
        let speaks = |text: &u64| {
            self.names
                .get(text)
                .is_some_and(|names| names.iter().any(|name| subject(name)))
        };
        let claims = self.claims.iter().filter(|(text, _)| speaks(text));
        let own = claims.fold(Count::default(), |sum, (_, claim)| {
            let exact = claim.exact.saturating_mul(claim.all);
            sum.plus(Count { exact, ..*claim }, 1)
        });
        let calls = self
            .through
            .iter()
            .map(|(name, calls)| through(name, *calls));
        calls.fold([own, own], |[alone, whole], [calls, asks]| {
            [alone.plus(calls, 1), whole.plus(asks, 1)]
        })
    }

    /// Whether it makes every claim of `other`, which makes some.
    pub(crate) fn says(&self, other: &Self) -> bool {
        !other.claims.is_empty() && other.claims().all(|claim| self.claims.contains_key(&claim))
    }

    /// What it says, each claim by its hash.
    pub(crate) fn claims(&self) -> impl Iterator<Item = u64> + '_ {
        self.claims.keys().copied()
    }
}

/// Reads the steps of a function of `file`.
struct Reader<'h> {
    file: &'h str,
    helpers: &'h Helpers<'h>,
    params: &'h [String],
}

impl Reader<'_> {
    fn read(&self, asked: &mut Asked, steps: &[Step], place: Place) {
        let mut place = place;
        for step in steps {
            self.step(asked, step, place);
            place = place.inside(!may_leave(step));
        }
    }

    fn step(&self, asked: &mut Asked, step: &Step, place: Place) {
        match step {
            Step::Asks(claim) => {
                asked.claim(claim, place);
                self.limit(asked, &claim.limits);
            }
            Step::Call(name) => {
                let asks = self.helpers.count(self.file, name).when(place.sure);
                let calls = [Count::plain(1).when(place.sure), asks];
                asked.call(declared(name), calls, place.times);
            }
            Step::Gives(given) => self.given(asked, given),
            Step::When(inner) => self.read(asked, inner, place.inside(false)),
            Step::Closure(inner) => self.read(asked, inner, place),
            Step::Loop(times, inner) => {
                let times_over = place.times.saturating_mul(times.unwrap_or(1));
                let inside = place.inside(times.is_some());
                self.read(
                    asked,
                    inner,
                    Place {
                        times: times_over,
                        ..inside
                    },
                );
            }
            Step::Either(arms) => self.arms(asked, arms, place),
            _ => {}
        }
    }

    /// Each arm asks for sure once there is none that lets the test pass without a question.
    fn arms(&self, asked: &mut Asked, arms: &[Vec<Step>], place: Place) {
        let fails = |arm: &Vec<Step>| can_fail(arm, self.askers());
        let place = place.inside(arms.iter().all(fails));
        for arm in arms {
            self.read(asked, arm, place);
        }
    }

    const fn askers(&self) -> &Askers {
        &self.helpers.askers
    }

    /// What a function that asks is handed is part of the question.
    fn given(&self, asked: &mut Asked, given: &Given) {
        if self.helpers.count(self.file, &given.name).all == 0 {
            return;
        }
        let _new = asked.said.insert(given.text());
        let places = self.helpers.limited(self.file, &given.name);
        self.limit(asked, &given.limits(places));
    }

    fn limit(&self, asked: &mut Asked, limits: &[Limit]) {
        let number = |name: &str| self.helpers.number(self.file, name);
        let limits = limits.iter();
        limits.for_each(|limit| limit.join(&mut asked.limits, &number, self.params));
    }
}
