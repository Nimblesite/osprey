//! [CI-CODE-RULES] What a function does, reduced to what decides whether a test can fail.

use crate::helpers::Helpers;
use crate::term::Term;
use crate::Body;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// What an assertion asks: the hash of what it says, and whether it pins a value down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Claim {
    text: u64,
    exact: bool,
}

impl Claim {
    /// The claim about `terms`.
    pub(crate) fn of(terms: &[&Term], exact: bool) -> Self {
        let mut hasher = DefaultHasher::new();
        format!("{terms:?}").hash(&mut hasher);
        let text = hasher.finish();
        Self { text, exact }
    }
}

/// One step of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// An assertion that the code can fail.
    Asks(Claim),
    /// An assertion that holds whatever the code does.
    Hollow,
    /// A failure without a question: `panic!`, `throw`.
    Throw,
    /// A call of a function that may ask in its place.
    Call(String),
    /// The function ends here.
    Exit,
    /// Steps that run only under a condition, with nothing to say otherwise.
    When(Vec<Step>),
    /// One of these runs.
    Either(Vec<Vec<Step>>),
    /// The body of a closure: an exit in it leaves only the closure.
    Closure(Vec<Step>),
    /// Steps that run once for each of so many cases; 1 when nobody can say.
    Loop(u64, Vec<Step>),
    /// Steps whose failure is caught and dropped.
    Dropped(Vec<Step>),
}

/// The name of a function that is called as `module::name`, `.name` or `name`, as it is declared.
pub(crate) fn declared(called: &str) -> &str {
    called.rsplit("::").next().unwrap_or(called)
}

/// The names of the functions that ask something themselves.
pub(crate) type Askers = BTreeSet<String>;

/// Whether some step can fail on every way through.
#[must_use]
pub(crate) fn can_fail(steps: &[Step], askers: &Askers) -> bool {
    for step in steps {
        match step {
            Step::Exit => return false,
            step if fails(step, askers) => return true,
            _ => {}
        }
    }
    false
}

fn fails(step: &Step, askers: &Askers) -> bool {
    match step {
        Step::Asks(_) | Step::Throw => true,
        Step::Call(name) => askers.contains(declared(name)),
        Step::When(steps) => throws(steps),
        Step::Either(arms) => {
            arms.iter().any(|arm| throws(arm))
                || (!arms.is_empty() && arms.iter().all(|arm| can_fail(arm, askers)))
        }
        Step::Closure(steps) => can_fail(steps, askers),
        Step::Loop(times, steps) => *times > 0 && can_fail(steps, askers),
        Step::Hollow | Step::Exit | Step::Dropped(_) => false,
    }
}

/// Whether the steps end in a failure of their own, which makes the condition around them the question.
fn throws(steps: &[Step]) -> bool {
    steps
        .iter()
        .take_while(|step| **step != Step::Exit)
        .any(|step| match step {
            Step::Throw => true,
            Step::When(inner) | Step::Closure(inner) | Step::Loop(_, inner) => throws(inner),
            Step::Either(arms) => arms.iter().any(|arm| throws(arm)),
            _ => false,
        })
}

/// How often a test gives up before it has asked anything: `if no_tool() { return; }`.
#[must_use]
pub(crate) fn skips(steps: &[Step]) -> u64 {
    let gives_up = |steps: &Vec<Step>| steps.contains(&Step::Exit) && !throws(steps);
    let count = steps
        .iter()
        .take_while(|step| !matches!(step, Step::Asks(_)))
        .filter(|step| match step {
            Step::When(inner) => gives_up(inner),
            Step::Either(arms) => arms.iter().any(gives_up),
            _ => false,
        })
        .count();
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// How many assertions hold whatever the code does.
#[must_use]
pub(crate) fn hollow(steps: &[Step]) -> u64 {
    steps
        .iter()
        .map(|step| match step {
            Step::Hollow => 1,
            Step::When(inner)
            | Step::Closure(inner)
            | Step::Loop(_, inner)
            | Step::Dropped(inner) => hollow(inner),
            Step::Either(arms) => arms.iter().map(|arm| hollow(arm)).sum(),
            Step::Asks(_) | Step::Throw | Step::Call(_) | Step::Exit => 0,
        })
        .sum()
}

/// The functions that can fail, directly or through each other.
pub(crate) fn askers<'a>(bodies: &(impl Iterator<Item = &'a Body> + Clone)) -> Askers {
    let mut known = Askers::new();
    loop {
        let more: Vec<String> = bodies
            .clone()
            .filter(|body| !known.contains(&body.name) && can_fail(&body.steps, &known))
            .map(|body| body.name.clone())
            .collect();
        if more.is_empty() {
            return known;
        }
        known.extend(more);
    }
}

/// The names of the functions that `steps` call.
pub(crate) fn called(steps: &[Step]) -> BTreeSet<String> {
    let of = |step: &Step| match step {
        Step::Call(name) => BTreeSet::from([declared(name).trim_start_matches('.').to_owned()]),
        Step::When(inner) | Step::Closure(inner) | Step::Loop(_, inner) | Step::Dropped(inner) => {
            called(inner)
        }
        Step::Either(arms) => arms.iter().flat_map(|arm| called(arm)).collect(),
        _ => BTreeSet::new(),
    };
    steps.iter().flat_map(of).collect()
}

/// How many things are asked, and how many of them pin a value down.
pub(crate) type Count = (u64, u64);

fn plus(a: Count, b: Count, times: u64) -> Count {
    let sum = |a: u64, b: u64| a.saturating_add(b.saturating_mul(times));
    (sum(a.0, b.0), sum(a.1, b.1))
}

/// How much a test asks: each claim once, with the cases it is asked for, and what the functions that it calls ask.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Asked {
    claims: BTreeMap<u64, (bool, u64)>,
    /// Its calls of functions that ask, and what those ask in all.
    calls: u64,
    helped: Count,
    uses: BTreeSet<String>,
}

impl Asked {
    /// What `steps` of `file` ask.
    pub(crate) fn by(steps: &[Step], file: &str, helpers: &Helpers<'_>) -> Self {
        let mut asked = Self::default();
        asked.read(steps, &|name| helpers.count(file, name), 1);
        asked.uses = called(steps);
        asked
    }

    fn read(&mut self, steps: &[Step], helped: &dyn Fn(&str) -> Count, times: u64) {
        for step in steps {
            match step {
                Step::Asks(claim) => {
                    let known = self.claims.entry(claim.text).or_insert((claim.exact, 0));
                    known.1 = known.1.max(times);
                }
                Step::Call(name) => self.call(helped(name), times),
                Step::When(inner) | Step::Closure(inner) => self.read(inner, helped, times),
                Step::Loop(more, inner) => {
                    self.read(inner, helped, times.saturating_mul(*more));
                }
                Step::Either(arms) => arms.iter().for_each(|arm| self.read(arm, helped, times)),
                _ => {}
            }
        }
    }

    fn call(&mut self, asks: Count, times: u64) {
        self.helped = plus(self.helped, asks, times);
        self.calls = plus((self.calls, 0), (asks.0.min(1), 0), times).0;
    }

    /// Adds what another test of the same name asks.
    pub(crate) fn add(&mut self, other: &Self) {
        self.calls = self.calls.saturating_add(other.calls);
        self.helped = plus(self.helped, other.helped, 1);
        self.claims.extend(&other.claims);
        self.uses.extend(other.uses.iter().cloned());
    }

    /// The names of the functions it calls.
    pub(crate) fn uses(&self) -> impl Iterator<Item = &str> {
        self.uses.iter().map(String::as_str)
    }

    /// How much it asks by itself, where a call of a function that asks is one question.
    pub(crate) fn alone(&self) -> Count {
        plus(self.own(), (self.calls, 0), 1)
    }

    /// How much it asks together with the functions that it calls.
    pub(crate) fn whole(&self) -> Count {
        plus(self.own(), self.helped, 1)
    }

    fn own(&self) -> Count {
        let sum = |exact: bool| {
            let claims = self.claims.values().filter(|(own, _)| *own || !exact);
            claims.map(|(_, times)| *times).sum::<u64>()
        };
        (sum(false), sum(true))
    }

    /// What it says, each claim by its hash.
    pub(crate) fn claims(&self) -> impl Iterator<Item = u64> + '_ {
        self.claims.keys().copied()
    }
}
