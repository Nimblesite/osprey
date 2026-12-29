//! [CI-CODE-RULES] What a function does, reduced to what decides whether a test can fail.

use crate::limits::{self, Given, Limit};
use crate::shape::{Shape, Shows};
use crate::term::Term;
use crate::Body;
use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};

/// What an assertion asks.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Claim {
    /// The hash of what it says.
    pub text: u64,
    /// The names in it.
    pub names: BTreeSet<String>,
    /// Whether it pins a value down.
    pub exact: bool,
    /// How far off the answer may be.
    pub limits: Vec<Limit>,
}

impl Claim {
    /// The claim about `terms`.
    pub(crate) fn of(terms: &[&Term], exact: bool) -> Self {
        let mut hasher = DefaultHasher::new();
        let said = format!("{terms:?}");
        said.hash(&mut hasher);
        let text = hasher.finish();
        let names = words(&said);
        let held = !terms.contains(&&Term::Bool(false));
        let limits = terms.iter().flat_map(|term| limits::of(term, held));
        Self {
            text,
            names,
            exact,
            limits: limits.collect(),
        }
    }

    /// The claim with one more limit: `amount` says how far off what it asks `about` may be.
    pub(crate) fn within(mut self, about: &Term, upper: bool, amount: &Term) -> Self {
        self.limits.push(Limit::new(&about.shown(), upper, amount));
        self
    }
}

/// The names and the paths in a text.
pub(crate) fn words(said: &str) -> BTreeSet<String> {
    let words = said.split(|sign: char| !sign.is_alphanumeric() && sign != '_');
    words.map(str::to_owned).chain(whole_paths(said)).collect()
}

/// The words in the text of a claim, paths whole, with a pattern's `\/` and `\.` read as what they stand for.
fn whole_paths(said: &str) -> Vec<String> {
    let plain = said.replace("\\n", " ").replace('\\', "");
    let within = |sign: char| sign.is_alphanumeric() || matches!(sign, '_' | '-' | '.' | '/');
    let words = plain.split(|sign| !within(sign));
    let words = words.map(|word| word.trim_matches(['.', '/']).to_owned());
    words.collect()
}

/// Names of values and functions, each as it is written where it stands.
pub(crate) type Names = BTreeSet<String>;

/// One step of a function.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step {
    /// An assertion that the code can fail.
    Asks(Claim),
    /// An assertion that holds whatever the code does.
    Hollow,
    /// A failure without a question: `panic!`, `throw`.
    Throw,
    /// A call of a function that may ask in its place.
    Call(String),
    /// What a call hands to the function it calls.
    Gives(Given),
    /// The function makes one of this name for itself.
    Owns(String),
    /// The function ends here.
    Exit,
    /// The turn of the loop ends here: `break`, `continue`.
    Next,
    /// Steps that run only under a condition, with nothing to say otherwise.
    When(Vec<Step>),
    /// One of these runs.
    Either(Vec<Vec<Step>>),
    /// The body of a closure: an exit in it leaves only the closure.
    Closure(Vec<Step>),
    /// A function that is handed on: nobody can say whether it is called, or who hears that it failed.
    Handed(Vec<Step>),
    /// Steps that run once for each of so many cases; none when nobody can say how many, or whether there is one.
    Loop(Option<u64>, Vec<Step>),
    /// Steps whose failure is caught and dropped.
    Dropped(Vec<Step>),
    /// The test passes when it panics, with this said about how.
    Panics(String),
    /// These names get a value that is made of those.
    Sets(Names, Names),
    /// What stands here is asked about.
    Aims(Names),
    /// What a call hands to the function of this name, for a question in it.
    Feeds(String, Names),
    /// The function that starts here does nothing until somebody awaits or drives what it answers.
    Later,
    /// The next call of the function of this name is awaited.
    Awaits(String),
    /// The function's answer is made of these.
    Answers(Names),
    /// What a question is about.
    Shows(Shows),
    /// What the function's answer is.
    Yields(Shape),
}

/// The name of a function that is called as `module::name`, `.name` or `name`, as it is declared.
pub(crate) fn declared(called: &str) -> &str {
    called.rsplit("::").next().unwrap_or(called)
}

/// The names of the functions that ask something themselves.
pub(crate) type Askers = BTreeSet<String>;

/// Whether the steps may leave what stands around them: the function, or a turn of a loop.
pub(crate) fn leaves(steps: &[Step]) -> bool {
    steps.iter().any(|step| match step {
        Step::Exit | Step::Next => true,
        Step::When(inner) => leaves(inner),
        Step::Either(ways) => ways.iter().any(|way| leaves(way)),
        Step::Loop(_, inner) => exits(inner),
        _ => false,
    })
}

/// Whether the steps may leave the function.
fn exits(steps: &[Step]) -> bool {
    steps.iter().any(|step| match step {
        Step::Exit => true,
        Step::When(inner) | Step::Loop(_, inner) => exits(inner),
        Step::Either(ways) => ways.iter().any(|way| exits(way)),
        _ => false,
    })
}

/// Whether some step can fail on every way through.
#[must_use]
pub(crate) fn can_fail(steps: &[Step], askers: &Askers) -> bool {
    for step in steps {
        match step {
            Step::Exit | Step::Next => return false,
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
        Step::Closure(steps) | Step::Handed(steps) => can_fail(steps, askers),
        Step::Loop(times, steps) => *times != Some(0) && can_fail(steps, askers),
        _ => false,
    }
}

/// Whether the steps end in a failure of their own, which makes the condition around them the question.
pub(crate) fn throws(steps: &[Step]) -> bool {
    steps
        .iter()
        .take_while(|step| **step != Step::Exit)
        .any(|step| match step {
            Step::Throw => true,
            Step::When(inner)
            | Step::Closure(inner)
            | Step::Handed(inner)
            | Step::Loop(_, inner) => throws(inner),
            Step::Either(arms) => arms.iter().any(|arm| throws(arm)),
            _ => false,
        })
}

/// The steps after a value of the names `asked` was looked at, for the ways that it may lead: it is asked about where one
/// of them fails.
pub(crate) fn judged(asked: Names, ways: &[Vec<Step>]) -> Option<Step> {
    let fails = ways.iter().any(|way| throws(way));
    fails.then_some(Step::Aims(asked))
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
            | Step::Handed(inner)
            | Step::Loop(_, inner)
            | Step::Dropped(inner) => hollow(inner),
            Step::Either(arms) => arms.iter().map(|arm| hollow(arm)).sum(),
            _ => 0,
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

/// The name of a called function, without its module and the dot of a method.
pub(crate) fn bare(called: &str) -> &str {
    declared(called).trim_start_matches('.')
}

/// The names of the functions that `steps` call.
pub(crate) fn called(steps: &[Step]) -> BTreeSet<String> {
    let paths = paths(steps);
    paths.iter().map(|path| bare(path).to_owned()).collect()
}

/// What `steps` call, each as it is called: `name`, `module::name` or `.name`.
pub(crate) fn paths(steps: &[Step]) -> BTreeSet<String> {
    named(steps, &|step| match step {
        Step::Call(name) => Some(name),
        _ => None,
    })
}

/// The names of the functions that `steps` make for themselves.
pub(crate) fn owned(steps: &[Step]) -> BTreeSet<String> {
    named(steps, &|step| match step {
        Step::Owns(name) => Some(name),
        _ => None,
    })
}

/// The name that `one` finds in each of the steps, and in the ones inside them.
fn named(steps: &[Step], one: &dyn Fn(&Step) -> Option<&String>) -> BTreeSet<String> {
    let of = |step: &Step| match step {
        Step::When(inner)
        | Step::Closure(inner)
        | Step::Handed(inner)
        | Step::Loop(_, inner)
        | Step::Dropped(inner) => named(inner, one),
        Step::Either(arms) => arms.iter().flat_map(|arm| named(arm, one)).collect(),
        step => one(step).into_iter().cloned().collect(),
    };
    steps.iter().flat_map(of).collect()
}

/// Whether the steps after `step` may be left out: it leaves the function, or the turn of the loop, on some way and
/// says nothing.
pub(crate) fn may_leave(step: &Step) -> bool {
    let quiet = |steps: &Vec<Step>| !throws(steps) && steps.iter().any(may_leave);
    match step {
        Step::Exit | Step::Next => true,
        Step::When(inner) => quiet(inner),
        Step::Either(arms) => arms.iter().any(quiet),
        Step::Loop(_, inner) => inner.iter().any(leaves_the_function),
        _ => false,
    }
}

fn leaves_the_function(step: &Step) -> bool {
    match step {
        Step::Exit => true,
        Step::When(inner) | Step::Loop(_, inner) => {
            !throws(inner) && inner.iter().any(leaves_the_function)
        }
        Step::Either(arms) => {
            let quiet = |arm: &Vec<Step>| !throws(arm) && arm.iter().any(leaves_the_function);
            arms.iter().any(quiet)
        }
        _ => false,
    }
}
