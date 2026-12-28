//! [PROOF-GUARD-VACUOUS] The third check of a theorem, which needs no signer: the run makes the shipped functions that it speaks
//! of useless, each one alone and all of them at once, and the theorem itself has to become false every time. What another
//! theorem notices does not help it, and an answer that Lean cannot work out is no `false`.

use crate::breaks::{self, useless::is_useless, Tried};
use crate::gates::Gate;
use crate::generated::stem;
use crate::manifest::{self, Entry};
use std::path::Path;

/// What the break is called that changes every answer of a function.
const EVERYWHERE: &str = "everywhere";

/// Why `theorem` of the proof file `entry` enforces nothing: each useless copy of the code that it accepts. Nothing when it
/// refuses them all.
///
/// # Errors
/// When this run has not broken the code that the file is about.
pub fn accepts(
    repo: &Path,
    entry: &Entry,
    gates: &[Gate],
    theorem: &str,
) -> Result<Option<String>, String> {
    let of = if entry.kind == manifest::PROVES_SOURCE {
        stem(&entry.path)
    } else {
        let gate = gates.iter().find(|g| g.modules.contains(&entry.path));
        &gate
            .ok_or_else(|| format!("{}: no gate proves it", entry.path))?
            .name
    };
    let all = breaks::tried(repo, of)?;
    let its: Vec<&Tried> = all.iter().filter(|one| one.theorem == theorem).collect();
    // A function that gives one answer by right has no useless copy. Then it is the other answer that has to be noticed.
    let mut wanted: Vec<&Tried> = its
        .iter()
        .copied()
        .filter(|one| is_useless(&one.name) || one.definition == breaks::TOGETHER)
        .collect();
    if wanted.is_empty() {
        wanted = its
            .into_iter()
            .filter(|one| one.name.starts_with(EVERYWHERE))
            .collect();
    }
    if wanted.is_empty() {
        return Ok(Some(
            "no useless copy of the code that it speaks of could be tried".to_owned(),
        ));
    }
    let accepted: Vec<String> = wanted
        .iter()
        .filter(|one| one.answer != breaks::FALSE)
        .map(|one| format!("{} {} ({})", one.definition, one.name, one.answer))
        .collect();
    Ok((!accepted.is_empty()).then(|| format!("it accepts useless code: {}", accepted.join(", "))))
}
