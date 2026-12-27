//! [PROOF-GUARD-ASSUMES] What makes each assumption of a theorem true. The
//! guard's auditor lists every assumption, with what the theorem's comment names
//! for it. An assumption for which nothing is named, or something that shows
//! nothing, may never hold in the shipped code, so its theorem counts for nothing.
//! Whether a named check really makes it true is for the signers to judge.

use crate::gates::read;
use crate::generated::stem;
use crate::manifest::{self, Entry};
use crate::{answers, named_check};
use std::collections::BTreeMap;
use std::path::Path;

/// What the comment of a theorem names for an assumption begins with.
const GIVEN: &str = "Given ";

/// One assumption, as the auditor lists it.
struct Assumption {
    /// Its name and what it says.
    shown: String,
    /// What makes it true, without the explanation after it. Empty when nothing is named.
    backing: String,
}

/// Why `theorem` of the proof file `entry` counts for nothing: each assumption
/// that nothing makes true. Nothing when there is no such assumption.
///
/// # Errors
/// When the guard has not answered in this run, or a file cannot be read.
pub fn unbacked(repo: &Path, entry: &Entry, theorem: &str) -> Result<Option<String>, String> {
    unbacked_after(repo, stem(&entry.path), theorem, &[])
}

/// The same, for a theorem that the theorems `before` stand on.
fn unbacked_after(
    repo: &Path,
    module: &str,
    theorem: &str,
    before: &[&str],
) -> Result<Option<String>, String> {
    let code = about(repo, module, theorem)?;
    let mut line = before.to_vec();
    line.push(theorem);
    let mut faults = Vec::new();
    for one in assumptions(repo, module, theorem)? {
        // The rule of the code that answers `true`; [`idle`] asks whether anything calls it.
        if code.contains(&one.backing) {
            continue;
        }
        if let Some(why) = fault(repo, module, &one.backing, &line)? {
            faults.push(format!("`{}`: {why}", one.shown));
        }
    }
    Ok((!faults.is_empty()).then(|| {
        format!(
            "nothing in the shipped code is shown to make its assumption true: {}",
            faults.join(", ")
        )
    }))
}

/// The rule that an assumption of `theorem` leans on and that no shipped code
/// calls. `runs` are the definitions that shipped code calls.
///
/// # Errors
/// When the guard has not answered in this run.
pub fn idle(
    repo: &Path,
    module: &str,
    theorem: &str,
    runs: &[String],
) -> Result<Option<String>, String> {
    let code = about(repo, module, theorem)?;
    let called = |rule: &str| runs.iter().any(|one| is(rule, one));
    Ok(assumptions(repo, module, theorem)?
        .into_iter()
        .find(|one| code.contains(&one.backing) && !called(&one.backing))
        .map(|one| {
            format!(
                "nothing in the shipped code is shown to make its assumption true: `{}`: no shipped code calls {}",
                one.shown, one.backing
            )
        }))
}

fn about(repo: &Path, module: &str, theorem: &str) -> Result<Vec<String>, String> {
    let all = answers::lines(repo, module, "about")?;
    let mine = all.into_iter().filter(|(of, _)| of == theorem);
    Ok(mine.flat_map(|(_, code)| code).collect())
}

fn assumptions(repo: &Path, module: &str, theorem: &str) -> Result<Vec<Assumption>, String> {
    let all = answers::lines(repo, module, "assumes")?;
    let mine = all.into_iter().filter(|(of, _)| of == theorem);
    Ok(mine
        .map(|(_, fields)| {
            let field = |at: usize| fields.get(at).map_or("", String::as_str);
            Assumption {
                shown: format!("{} : {}", field(0), field(1)),
                backing: pointer(field(2)),
            }
        })
        .collect())
}

/// What `backing` names, without its explanation.
fn pointer(backing: &str) -> String {
    let named = backing.split_whitespace().next();
    named.unwrap_or_default().to_owned()
}

/// Why `name` makes no assumption of the last theorem in `line` true.
fn fault(repo: &Path, module: &str, name: &str, line: &[&str]) -> Result<Option<String>, String> {
    if name.is_empty() {
        return Ok(Some("its comment names no check".to_owned()));
    }
    if let Some((path, function)) = name.split_once('#') {
        let there = named_check::defined(repo, path, function)?;
        return Ok((!there)
            .then(|| format!("its comment names {name}, which is no function of shipped code")));
    }
    let Some((home, full)) = proved(repo, module, name)? else {
        return Ok(Some(format!(
            "its comment names {name}, which is no theorem about shipped code"
        )));
    };
    if line.contains(&full.as_str()) {
        return Ok(Some(format!(
            "its comment names {name}, which stands on this very theorem"
        )));
    }
    let why = unbacked_after(repo, &home, &full, line)?;
    Ok(why.map(|why| format!("its comment names {name}, and there {why}")))
}

/// The proof file and full name of the theorem `name`, which this run found to be
/// about shipped code. One in the proof file `module` goes first.
fn proved(repo: &Path, module: &str, name: &str) -> Result<Option<(String, String)>, String> {
    let entries = manifest::load(repo)?;
    let proofs = entries
        .iter()
        .filter(|e| [manifest::PROVES_SOURCE, manifest::PROVES_IR].contains(&e.kind.as_str()))
        .map(|e| stem(&e.path));
    for home in std::iter::once(module).chain(proofs) {
        // A proof file that this run did not ask about proves nothing.
        let theorems = answers::about(repo, home).unwrap_or_default();
        if let Some(full) = theorems.into_iter().find(|full| is(full, name)) {
            return Ok(Some((home.to_owned(), full)));
        }
    }
    Ok(None)
}

/// Whether `name` is `full`, or its end after a namespace.
fn is(full: &str, name: &str) -> bool {
    full.strip_suffix(name)
        .is_some_and(|before| !name.is_empty() && (before.is_empty() || before.ends_with('.')))
}

/// What the comment above `theorem` in the Lean text of a proof file names for
/// each assumption. A signer judges this too, so it has to stand there when they sign.
#[must_use]
pub fn given(lean: &str, theorem: &str) -> BTreeMap<String, String> {
    let short = theorem.rsplit('.').next().unwrap_or(theorem);
    let header = format!("theorem {short}");
    let ends = |rest: &str| !rest.starts_with(|c: char| c.is_alphanumeric() || "_'!?.".contains(c));
    let above = lean
        .match_indices(&header)
        .find(|(at, _)| {
            lean.get(at.saturating_add(header.len())..)
                .is_some_and(ends)
        })
        .and_then(|(at, _)| lean.get(..at));
    let comment = above
        .and_then(|text| text.rsplit_once("/--"))
        .map(|(_, c)| c);
    let lines = comment.unwrap_or_default().lines().map(str::trim);
    lines
        .filter_map(|line| line.strip_prefix(GIVEN)?.split_once(':'))
        .map(|(name, backing)| (name.trim().to_owned(), pointer(backing)))
        .collect()
}

/// Whether the proof file `path` named the same checks for `theorem` in `commit` as it does now.
///
/// # Errors
/// When the proof file cannot be read.
pub fn named_when_signed(
    repo: &Path,
    path: &str,
    theorem: &str,
    then: &str,
) -> Result<bool, String> {
    let before = given(then, theorem);
    let now = given(&read(&repo.join(path))?, theorem);
    Ok(now
        .iter()
        .all(|(name, backing)| before.get(name) == Some(backing)))
}
