//! How many findings a run reported, by what they do to a build.

use osprey_types::{LintLevel, LintLevels, TypeWarning};

/// How many reported findings fail every build, and how many fail only
/// under `--warnings-as-errors`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reported {
    pub(crate) denied: usize,
    pub(crate) warned: usize,
}

impl Reported {
    /// The count of `warnings` at the levels that a project sets.
    pub(super) fn of(levels: &LintLevels, warnings: &[TypeWarning]) -> Self {
        let count = |level| {
            let at = warnings.iter().filter(|w| levels.level(w.rule) == level);
            at.count()
        };
        Self {
            denied: count(LintLevel::Deny),
            warned: count(LintLevel::Warn),
        }
    }
}
