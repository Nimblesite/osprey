//! [CI-CODE-RULES] What a function does, reduced to what decides whether a test can fail.

use super::Body;
use std::collections::BTreeSet;

/// One step of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// An assertion; `false` when it holds whatever the code does.
    Assert(bool),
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
    /// Steps whose failure is caught and dropped.
    Dropped(Vec<Step>),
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
        Step::Assert(sound) => *sound,
        Step::Throw => true,
        Step::Call(name) => askers.contains(name),
        Step::When(steps) => throws(steps),
        Step::Either(arms) => {
            arms.iter().any(|arm| throws(arm))
                || (!arms.is_empty() && arms.iter().all(|arm| can_fail(arm, askers)))
        }
        Step::Closure(steps) => can_fail(steps, askers),
        Step::Exit | Step::Dropped(_) => false,
    }
}

/// Whether the steps end in a failure of their own, which makes the condition around them the question.
fn throws(steps: &[Step]) -> bool {
    steps
        .iter()
        .take_while(|step| **step != Step::Exit)
        .any(|step| match step {
            Step::Throw => true,
            Step::When(inner) | Step::Closure(inner) => throws(inner),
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
        .take_while(|step| **step != Step::Assert(true))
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
            Step::Assert(sound) => u64::from(!sound),
            Step::When(inner) | Step::Closure(inner) | Step::Dropped(inner) => hollow(inner),
            Step::Either(arms) => arms.iter().map(|arm| hollow(arm)).sum(),
            Step::Throw | Step::Call(_) | Step::Exit => 0,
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
