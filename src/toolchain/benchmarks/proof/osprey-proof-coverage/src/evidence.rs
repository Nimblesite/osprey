//! [PROOF-COVERAGE-ONE-RUN] Every score starts from zero, and everything it
//! counts was found out in the same run. A run begins by deleting all evidence
//! and naming itself: the code it is about, and a number that no other run has
//! (`scripts/proof/run-id.sh --start`). What a gate finds out is signed with that
//! name and the hash of the file, and nothing else is evidence: not a file of an
//! earlier run, and not one that changed since.

use crate::gates;
use crate::units::sorted_entries;
use std::path::Path;
use std::process::Command;

/// The name of the run under way.
pub const RUN: &str = "target/proof/run";
/// The signatures: `run<TAB>hash<TAB>path` for each piece of evidence.
pub const SIGNED: &str = "target/proof/signed";

/// The name of the run under way.
///
/// # Errors
/// When no run was started.
pub fn run(repo: &Path) -> Result<String, String> {
    let name = gates::read(&repo.join(RUN)).unwrap_or_default();
    match name.trim() {
        "" => Err(format!(
            "{RUN} names no run: a score is measured in one run, from zero; start it with scripts/proof/run-id.sh --start"
        )),
        named => Ok(named.to_owned()),
    }
}

/// The text of `file`, a path from the root of the repository, when this very
/// run found it out.
///
/// # Errors
/// When no run is under way, `file` cannot be read, or this run did not sign it
/// as it is now.
pub fn read(repo: &Path, file: &str) -> Result<String, String> {
    let run = run(repo)?;
    let text = gates::read(&repo.join(file))?;
    let signed = format!("{run}\t{}\t{file}", hash(repo, file)?);
    let mut others = Vec::new();
    for list in sorted_entries(&repo.join(SIGNED)) {
        let names = gates::read(&list)?;
        if names.lines().any(|line| line == signed) {
            return Ok(text);
        }
        others.extend(
            names
                .lines()
                .filter(|l| l.ends_with(&format!("\t{file}")))
                .filter_map(|l| l.split('\t').next().map(str::to_owned)),
        );
    }
    Err(match others.first() {
        Some(other) if *other == run => {
            format!("{file} changed after this run found it out: the run gives no score")
        }
        Some(other) => {
            format!("{file} is from the run {other}, not from {run}: one run gives one score")
        }
        None => format!("{file} is not from this run: nothing in it signed the file"),
    })
}

/// The hash that git gives the file as it is.
fn hash(repo: &Path, file: &str) -> Result<String, String> {
    let output = Command::new("git")
        .args(["hash-object", "--no-filters"])
        .arg(repo.join(file))
        .output()
        .map_err(|e| format!("git hash-object: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(format!(
            "git hash-object {file}: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}
