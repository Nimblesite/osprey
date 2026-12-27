//! [PROOF-GUARD-ASSUMES] What makes each assumption of a theorem true. The
//! guard's auditor lists every assumption, with what the theorem's comment names
//! for it. An assumption for which nothing is named, or something that shows
//! nothing, may never hold in the shipped code, so its theorem counts for nothing.
//! Whether a named check really makes it true is for the signers to judge.

use crate::generated::stem;
use crate::manifest::{self, Entry};
use crate::{answers, lean_comments, named_check};
use std::path::Path;

/// What the comment of a theorem names for an assumption begins with.
const GIVEN: &str = "Given ";

/// How the auditor marks an assumption that a function of the code answers `true`.
const RULE: &str = "rule";

/// One assumption, as the auditor lists it.
struct Assumption {
    name: String,
    says: String,
    /// Whether it says that the function `backing` of the code answers `true`. Lean has read that off the
    /// assumption itself, so no comment can claim it.
    rule: bool,
    /// What makes it true, without the explanation after it. Empty when nothing is named.
    backing: String,
}

impl Assumption {
    fn shown(&self) -> String {
        format!("{} : {}", self.name, self.says)
    }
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
    let mut line = before.to_vec();
    line.push(theorem);
    let mut faults = Vec::new();
    for one in assumptions(repo, module, theorem)? {
        // The rule of the code that answers `true`; [`idle`] asks whether anything calls it.
        if one.rule {
            continue;
        }
        if let Some(why) = fault(repo, module, &one.backing, &line)? {
            faults.push(format!("`{}`: {why}", one.shown()));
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
    let called = |rule: &str| runs.iter().any(|one| is(rule, one));
    Ok(assumptions(repo, module, theorem)?
        .into_iter()
        .find(|one| one.rule && !called(&one.backing))
        .map(|one| {
            format!(
                "nothing in the shipped code is shown to make its assumption true: `{}`: no shipped code calls {}",
                one.shown(),
                one.backing
            )
        }))
}

fn assumptions(repo: &Path, module: &str, theorem: &str) -> Result<Vec<Assumption>, String> {
    let all = answers::lines(repo, module, "assumes")?;
    let mine = all.into_iter().filter(|(of, _)| of == theorem);
    Ok(mine
        .map(|(_, fields)| {
            let field = |at: usize| fields.get(at).map_or("", String::as_str);
            Assumption {
                name: field(0).to_owned(),
                says: field(1).to_owned(),
                rule: field(2) == RULE,
                backing: pointer(field(3)),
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

/// What the comment of `theorem`, by its full name, in the Lean text of a proof file names for each
/// assumption, line by line.
#[must_use]
pub fn given(lean: &str, theorem: &str) -> Vec<(String, String)> {
    let comment = lean_comments::above(lean, theorem).unwrap_or_default();
    comment
        .lines()
        .filter_map(|line| line.trim().strip_prefix(GIVEN)?.split_once(':'))
        .map(|(name, backing)| (name.trim().to_owned(), pointer(backing)))
        .collect()
}

/// Whether the comment of `theorem` named the same checks in `then`, the proof file as it was when somebody
/// signed, as Lean finds there now. A signer judges them too, so they have to stand there when they sign.
///
/// # Errors
/// When the guard has not answered in this run.
pub fn named_when_signed(
    repo: &Path,
    module: &str,
    theorem: &str,
    then: &str,
) -> Result<bool, String> {
    let before = given(then, theorem);
    let named = |name: &str| -> Vec<&str> {
        let its = before.iter().filter(|(one, _)| one == name);
        its.map(|(_, backing)| backing.as_str()).collect()
    };
    Ok(assumptions(repo, module, theorem)?
        .iter()
        .filter(|one| !one.rule && !one.backing.is_empty())
        .all(|one| named(&one.name) == [one.backing.as_str()]))
}
