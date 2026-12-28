//! [PROOF-COVERAGE-MEASURED] What each step of a run came to. A score is a figure only when every
//! step that it rests on ran to its end in this run. Without one of them it is
//! not measured, and that is never shown as 0%.
//!
//! `scripts/proof/score-run.sh` writes a line when a step starts and another when it ends, so a step
//! that something stopped stands there as started and never as passed.

use crate::gates::read;
use std::path::Path;

/// `step<TAB>started | ok | failed<TAB>why`, in the order they happened.
pub const STEPS: &str = "target/proof/steps.txt";

/// What the scores of code generated from Lean rest on.
pub const GENERATED: [&str; 5] = [
    "build",
    "generated proofs",
    "signatures",
    "measure",
    "same code",
];
/// What the scores of emitted IR rest on.
pub const COMPILED: [&str; 7] = [
    "build",
    "compiled proofs",
    "signatures",
    "compiled breaks",
    "measure",
    "measure compiled",
    "same code",
];

/// The steps of the run under way, or of the last one.
#[derive(Debug, Default)]
pub struct Steps(String);

impl Steps {
    /// The steps that `repo` holds. Before any run there are none.
    #[must_use]
    pub fn load(repo: &Path) -> Self {
        Self(read(&repo.join(STEPS)).unwrap_or_default())
    }

    /// Why nothing that rests on the steps `needed` is measured, or nothing when it is.
    #[must_use]
    pub fn missing(&self, needed: &[&str]) -> Option<String> {
        needed.iter().find_map(|step| self.fault(step))
    }

    fn fault(&self, step: &str) -> Option<String> {
        let last = self.0.lines().rev().find_map(|line| {
            let (name, rest) = line.split_once('\t')?;
            (name == step).then(|| rest.split_once('\t').unwrap_or((rest, "")))
        });
        match last {
            Some(("ok", _)) => None,
            Some(("failed", why)) => Some(format!("the step `{step}` failed: {why}")),
            Some(_) => Some(format!("the step `{step}` was cut short")),
            None => Some(format!("the step `{step}` didn't run")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Steps;

    fn missing(text: &str, needed: &[&str]) -> Option<String> {
        Steps(text.to_owned()).missing(needed)
    }

    #[test]
    fn only_a_step_that_ended_well_is_measured() {
        let run = "build\tstarted\nbuild\tok\nproofs\tstarted\nproofs\tfailed\tno mlir-opt\nbreaks\tstarted\n";
        assert_eq!(missing(run, &["build"]), None);
        let why = |step| missing(run, &["build", step]).unwrap_or_default();
        assert_eq!(why("proofs"), "the step `proofs` failed: no mlir-opt");
        assert_eq!(why("breaks"), "the step `breaks` was cut short");
        assert_eq!(why("measure"), "the step `measure` didn't run");
    }

    #[test]
    fn the_last_word_about_a_step_holds() {
        assert_eq!(missing("a\tfailed\tx\na\tstarted\na\tok\n", &["a"]), None);
        assert!(missing("a\tok\na\tstarted\n", &["a"]).is_some());
        assert!(missing("", &["a"]).is_some(), "no run measured anything");
    }
}
