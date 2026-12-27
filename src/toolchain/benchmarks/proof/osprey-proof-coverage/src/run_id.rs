//! [PROOF-COVERAGE-ONE-RUN] Every score starts from zero, and everything it
//! counts was found out in the same run. A run begins by deleting all evidence
//! and naming itself (`scripts/proof/run-id.sh --start`): the code it is about,
//! and a number no other run has. Each piece of evidence carries that name.

use crate::gates::read;
use std::path::Path;

/// The name of the run under way.
pub const RUN: &str = "target/proof/run";

/// Holds only when `text`, the evidence in `file`, is from the run under way.
///
/// # Errors
/// When no run is under way, or the evidence is from another one or says nothing.
pub fn require(repo: &Path, file: &str, text: &str) -> Result<(), String> {
    let run = read(&repo.join(RUN)).map_err(|e| {
        format!("no run is under way: start one with scripts/proof/run-id.sh --start ({e})")
    })?;
    let from = text.lines().find_map(|l| l.strip_prefix("run\t"));
    if !run.trim().is_empty() && from == Some(run.trim()) {
        Ok(())
    } else {
        Err(format!(
            "{file} is from {}, not from this run: one run gives one score",
            from.unwrap_or("no known run")
        ))
    }
}
