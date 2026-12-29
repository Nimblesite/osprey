//! [CI-CODE-RULES] How much a test asks, and what it runs to ask it.

use crate::flow::{bare, can_fail, declared, may_leave, owned, paths, Askers, Claim, Names, Step};
use crate::helpers::Helpers;
use crate::limits::{Given, Limit, Limits};
use crate::shape::{Shape, Shows};
use crate::trace::Trace;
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
    /// The ones of these that stand in no function that is handed on.
    pub direct: u64,
}

impl Count {
    /// So many questions that pin nothing down.
    pub(crate) const fn plain(all: u64) -> Self {
        Self {
            all,
            exact: 0,
            sure: all,
            direct: all,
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
            direct: with(self.direct, other.direct),
        }
    }

    /// The same, asked in this place.
    fn at(self, place: Place) -> Self {
        Self {
            sure: if place.sure { self.sure } else { 0 },
            direct: if place.is_direct() { self.direct } else { 0 },
            ..self
        }
    }

    /// Whether it is as much as `other` in every way.
    pub(crate) fn holds(self, other: Self) -> bool {
        self.asks_as_much(other) && self.sure >= other.sure && self.direct >= other.direct
    }

    /// Whether it is as much as `other`, wherever it is asked.
    pub(crate) fn asks_as_much(self, other: Self) -> bool {
        self.all >= other.all && self.exact >= other.exact
    }
}

/// How often a function that asks is called, and what these calls ask in all.
pub(crate) type Calls = [Count; 2];

/// Where a step stands: how many times over it runs, whether it does so whatever happens, and whether in a function
/// that is handed on.
#[derive(Clone, Copy)]
struct Place {
    times: u64,
    sure: bool,
    handed: bool,
}

impl Place {
    /// A place inside it that may not be reached unless it is `sure`.
    const fn inside(self, sure: bool) -> Self {
        Self {
            sure: self.sure && sure,
            ..self
        }
    }

    /// The place in a function that is handed on.
    const fn handed(self) -> Self {
        Self {
            handed: true,
            ..self
        }
    }

    /// The place in a loop that runs so many times over, or nobody can say how many.
    fn over(self, times: Option<u64>) -> Self {
        Self {
            times: self.times.saturating_mul(times.unwrap_or(1)),
            ..self.inside(times.is_some())
        }
    }

    const fn is_direct(self) -> bool {
        self.sure && !self.handed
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
    pub runs: Names,
    /// The ones of these that its questions are about.
    pub about: Names,
    /// The ones of these that its answer is made of.
    pub answers: Names,
    /// What is said about how it panics, where that is what passes.
    pub panics: Option<String>,
    /// How far off each answer may be.
    pub limits: Limits,
    /// The hashes of all that it says, what it hands to the functions that ask for it included.
    pub said: BTreeSet<u64>,
    /// What each of its questions is about.
    pub shows: Vec<Shows>,
    /// What its answer is, where it ends.
    pub yields: Vec<Shape>,
    /// Its parameters, by their places.
    pub params: Vec<String>,
}

impl Asked {
    /// What a function of `file` asks.
    pub(crate) fn by(body: &Body, file: &str, helpers: &Helpers<'_>) -> Self {
        let mut asked = Self {
            params: body.params.clone(),
            ..Self::default()
        };
        let mut reader = Reader {
            file,
            helpers,
            params: &body.params,
            trace: Trace::default(),
            awaited: None,
        };
        reader.read(&mut asked, &body.steps, START);
        asked.follow(&body.steps, reader.trace);
        asked
    }

    /// Notes what `steps` call, and which of that `trace` says the questions are about.
    fn follow(&mut self, steps: &[Step], trace: Trace) {
        let own = owned(steps);
        let of_file = |name: &String| !name.starts_with('.') && !own.contains(name);
        let paths = paths(steps);
        self.uses = paths.iter().map(|path| bare(path).to_owned()).collect();
        self.runs = paths.into_iter().filter(of_file).collect();
        let [about, answers] = trace.ends();
        self.about = about.intersection(&self.runs).cloned().collect();
        self.answers = answers.intersection(&self.runs).cloned().collect();
        self.shaped(&|shape, own| {
            shape.only(&|name| own.runs.contains(name) || own.params.contains(name))
        });
    }

    /// Changes what is known of its questions and its answer, one value at a time.
    fn shaped(&mut self, change: &dyn Fn(&Shape, &Self) -> Shape) {
        let yields = self.yields.iter().map(|shape| change(shape, self));
        let yields = yields.collect();
        let shows = self.shows.iter().map(|shows| Shows {
            through: shows.through.clone(),
            places: shows.places.iter().map(|one| change(one, self)).collect(),
            direct: shows.direct,
        });
        self.shows = shows.collect();
        self.yields = yields;
    }

    /// Takes in what the names of its claims stand for in its file, and the functions that it calls by other names.
    pub(crate) fn know(&mut self, source: &Source) {
        for names in self.names.values_mut() {
            let known = names.iter().filter_map(|name| source.values.get(name));
            let more: BTreeSet<String> = known.flatten().cloned().collect();
            names.extend(more);
        }
        for names in [&mut self.runs, &mut self.about, &mut self.answers] {
            *names = names.iter().map(|name| source.real(name)).collect();
        }
        self.shaped(&|shape, _| shape.renamed(&|name| source.real(name)));
    }

    fn claim(&mut self, claim: &Claim, place: Place) {
        drop(self.names.insert(claim.text, claim.names.clone()));
        let _new = self.said.insert(claim.text);
        let known = self.claims.entry(claim.text).or_default();
        known.exact = u64::from(claim.exact);
        known.all = known.all.max(place.times);
        let here = Count::plain(place.times).at(place);
        known.sure = known.sure.max(here.sure);
        known.direct = known.direct.max(here.direct);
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
        self.about.extend(other.about.iter().cloned());
        self.answers.extend(other.answers.iter().cloned());
        self.panics = self.panics.take().or_else(|| other.panics.clone());
        self.add_shapes(other);
    }

    fn add_shapes(&mut self, other: &Self) {
        if self.params.is_empty() {
            self.params.clone_from(&other.params);
        }
        self.shows.extend(other.shows.iter().cloned());
        self.yields.extend(other.yields.iter().cloned());
    }

    /// The names of the functions it calls.
    pub(crate) fn uses(&self) -> impl Iterator<Item = &str> {
        self.uses.iter().map(String::as_str)
    }

    /// How much it asks by itself, where a call of a function that asks is one question, and how much together with the
    /// functions that it calls.
    pub(crate) fn asks(&self) -> [Count; 2] {
        self.about(&|_| true, &|_, calls| calls)
    }

    /// How many claims it makes itself that hold a name for which `subject` is true.
    fn claimed(&self, subject: &dyn Fn(&str) -> bool) -> Count {
        let speaks = |text: &u64| {
            let mut names = self.names.get(text).into_iter().flatten();
            names.any(|name| subject(name))
        };
        let claims = self.claims.iter().filter(|(text, _)| speaks(text));
        claims.fold(Count::default(), |sum, (_, claim)| {
            let exact = claim.exact.saturating_mul(claim.all);
            sum.plus(Count { exact, ..*claim }, 1)
        })
    }

    /// The same, of the questions that hold a name for which `subject` is true, and what `through` says of the calls of
    /// each function that asks: how many there are, and what they ask in all.
    pub(crate) fn about(
        &self,
        subject: &dyn Fn(&str) -> bool,
        through: &dyn Fn(&str, Calls) -> [Count; 2],
    ) -> [Count; 2] {
        let own = self.claimed(subject);
        let calls = self.through.iter();
        let calls = calls.map(|(name, calls)| through(name, *calls));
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

/// Where a function starts.
const START: Place = Place {
    times: 1,
    sure: true,
    handed: false,
};

/// Reads the steps of a function of `file`.
struct Reader<'h> {
    file: &'h str,
    helpers: &'h Helpers<'h>,
    params: &'h [String],
    trace: Trace,
    /// The function whose next call is awaited.
    awaited: Option<String>,
}

impl Reader<'_> {
    fn read(&mut self, asked: &mut Asked, steps: &[Step], place: Place) {
        let mut place = place;
        for step in steps {
            self.step(asked, step, place);
            place = place.inside(!may_leave(step));
        }
    }

    fn step(&mut self, asked: &mut Asked, step: &Step, place: Place) {
        match step {
            Step::Asks(claim) => self.claim(asked, claim, place),
            Step::Call(name) => self.call(asked, name, place),
            Step::Gives(given) => self.given(asked, given),
            Step::When(inner) => self.read(asked, inner, place.inside(false)),
            Step::Closure(inner) => self.read(asked, inner, place),
            Step::Handed(inner) => self.read(asked, inner, place.handed()),
            Step::Loop(times, inner) => self.read(asked, inner, place.over(*times)),
            Step::Shows(shows) if self.is_asked(shows) => {
                asked.shows.push(self.shown(shows, place));
            }
            Step::Either(arms) => self.arms(asked, arms, place),
            other => self.noted(asked, other),
        }
    }

    fn call(&mut self, asked: &mut Asked, name: &str, place: Place) {
        let place = self.reached(name, place);
        let _awaited = self.awaited.take_if(|awaited| awaited == name);
        let asks = self.helpers.count(self.file, name).at(place);
        let calls = [Count::plain(1).at(place), asks];
        asked.call(declared(name), calls, place.times);
    }

    /// Where the function `name` runs that is called in `place`: one that nobody waits for may never do so.
    fn reached(&self, name: &str, place: Place) -> Place {
        let awaited = self.awaited.as_deref() == Some(name);
        if awaited || !self.helpers.is_later(self.file, name) {
            place
        } else {
            place.handed()
        }
    }

    /// What a question in `place` is about.
    fn shown(&self, shows: &Shows, place: Place) -> Shows {
        let through = shows.through.as_ref();
        let place = through.map_or(place, |name| self.reached(name, place));
        Shows {
            direct: place.is_direct(),
            ..shows.clone()
        }
    }

    fn claim(&self, asked: &mut Asked, claim: &Claim, place: Place) {
        asked.claim(claim, place);
        self.limit(asked, &claim.limits);
    }

    /// The steps that ask nothing and run nothing.
    fn noted(&mut self, asked: &mut Asked, step: &Step) {
        match step {
            Step::Awaits(name) => self.awaited = Some(name.clone()),
            Step::Panics(how) => asked.panics = Some(how.clone()),
            Step::Sets(to, from) => self.trace.set(to, from),
            Step::Aims(names) => self.trace.aim(names),
            Step::Answers(names) => self.trace.answer(names),
            Step::Yields(shape) => asked.yields.push(shape.clone()),
            Step::Feeds(name, names) if self.helpers.count(self.file, name).all > 0 => {
                self.trace.aim(names);
            }
            _ => {}
        }
    }

    /// Whether the language asks it, or a function of the tests that can fail.
    fn is_asked(&self, shows: &Shows) -> bool {
        let count = |name: &String| self.helpers.count(self.file, name).all;
        shows.through.as_ref().is_none_or(|name| count(name) > 0)
    }

    /// Each arm asks for sure once there is none that lets the test pass without a question.
    fn arms(&mut self, asked: &mut Asked, arms: &[Vec<Step>], place: Place) {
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
