//! [PROOF-GUARD-KIND] The proof guard's answer to what each theorem is about.
//! The marker in the manifest is only a claim; `Audit.lean` asks Lean and
//! writes `<Module>.answer` during the module's own proof run. A score counts a
//! theorem only when that answer names the function, so a model with the wrong
//! marker, or a proof that names real code without depending on it, adds nothing.

use crate::any_input::Settled;
use crate::evidence;
use crate::gates::Gate;
use crate::signatures::Counted;
use std::path::Path;

/// Where the score tool's own check of each proof writes its answer
/// (`scripts/proof/compiled-proofs.sh` and `source-proof-check.sh`).
pub const ANSWER_DIR: &str = "target/proof/answers";

/// `gates` with only the settled functions that the guard's answers confirm and
/// two agents have signed.
///
/// # Errors
/// When a module with a theorem to count has no answer.
pub fn confirmed(repo: &Path, gates: &[Gate]) -> Result<Vec<Gate>, String> {
    let counted = Counted::load(repo, gates)?;
    gates
        .iter()
        .map(|gate| {
            let mut settled = Vec::new();
            for one in &gate.settled {
                let file = format!("{ANSWER_DIR}/{}.answer", one.module);
                let answer = evidence::read(repo, &file).map_err(|e| {
                    format!("{}: no answer from the proof guard on what {} is about; run the proof gates first ({e})", gate.name, one.module)
                })?;
                for line in answer.lines().filter(|line| confirms(line, one)) {
                    let theorem = line.split('\t').nth(1).unwrap_or_default();
                    if counted.any(&gate.modules, theorem)? {
                        settled.push(one.clone());
                        break;
                    }
                }
            }
            Ok(Gate { settled, ..gate.clone() })
        })
        .collect()
}

/// Whether `about<TAB>theorem<TAB>code...` says that this theorem is about this
/// function. Lean prints both with the namespace they stand in.
fn confirms(line: &str, settled: &Settled) -> bool {
    let is = |full: &str, name: &str| full == name || full.ends_with(&format!(".{name}"));
    let mut fields = line.split('\t');
    fields.next() == Some("about")
        && fields.next().is_some_and(|f| is(f, &settled.theorem))
        && fields.any(|f| is(f, &settled.name))
}

/// Why this run could not check the proof file `module`, when it could not.
///
/// # Errors
/// When the run has not tried.
pub fn failed(repo: &Path, module: &str) -> Result<Option<String>, String> {
    let answer = evidence::read(repo, &format!("{ANSWER_DIR}/{module}.answer"))?;
    Ok(answer
        .lines()
        .find_map(|l| l.strip_prefix("failed\t").map(str::to_owned)))
}

/// Every theorem of the proof file `module` that the guard found sound and about
/// the code, with its namespace.
///
/// # Errors
/// When the guard has not answered in this run.
pub fn about(repo: &Path, module: &str) -> Result<Vec<String>, String> {
    Ok(lines(repo, module, "about")?
        .into_iter()
        .map(|(theorem, _)| theorem)
        .collect())
}

/// The theorems of `module` that speak of the code run on any input, and not only
/// on inputs that somebody picked [PROOF-COVERAGE-ANY-INPUT].
///
/// # Errors
/// When the guard has not answered in this run.
pub fn general(repo: &Path, module: &str) -> Result<Vec<String>, String> {
    Ok(lines(repo, module, "general")?
        .into_iter()
        .map(|(theorem, _)| theorem)
        .collect())
}

/// Whether the comment of `theorem` leaves out what goes wrong for a user when it is false.
///
/// # Errors
/// When the guard has not answered in this run.
pub fn unexplained(repo: &Path, module: &str, theorem: &str) -> Result<bool, String> {
    says(repo, module, "unexplained", theorem)
}

/// Whether the guard takes `theorem` for its definition written again [PROOF-GUARD-RESTATES].
///
/// # Errors
/// When the guard has not answered in this run.
pub fn restates(repo: &Path, module: &str, theorem: &str) -> Result<bool, String> {
    says(repo, module, "restates", theorem)
}

fn says(repo: &Path, module: &str, what: &str, theorem: &str) -> Result<bool, String> {
    Ok(lines(repo, module, what)?
        .iter()
        .any(|(one, _)| one == theorem))
}

/// A definition that a theorem is not shown to speak of for some inputs, and never tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hole {
    /// The theorem, with its namespace.
    pub theorem: String,
    /// The definition, with its namespace.
    pub definition: String,
    /// At which input.
    pub place: String,
    /// Whether Lean worked out that it says nothing there. Without that nobody knows.
    pub shown: bool,
}

/// Every hole in the theorems of `module`, and all that Lean could not decide or not in time [PROOF-GUARD-HOLES].
///
/// # Errors
/// When the guard has not answered in this run.
pub fn holes(repo: &Path, module: &str) -> Result<Vec<Hole>, String> {
    let mut found = Vec::new();
    for (word, shown) in [("hole", true), ("undecided", false)] {
        for (theorem, rest) in lines(repo, module, word)? {
            let mut rest = rest.into_iter();
            found.push(Hole {
                theorem,
                definition: rest.next().unwrap_or_default(),
                place: rest.next().unwrap_or_default(),
                shown,
            });
        }
    }
    Ok(found)
}

/// Each theorem on a line that starts with `what`, and the names after it.
///
/// # Errors
/// When the guard has not answered in this run.
pub fn lines(repo: &Path, module: &str, what: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let answer = evidence::read(repo, &format!("{ANSWER_DIR}/{module}.answer"))
        .map_err(|e| format!("no answer from the proof guard on what {module} is about: {e}"))?;
    let line = |line: &str| {
        let mut fields = line.split('\t').map(str::to_owned);
        let theorem = (fields.next()? == what).then(|| fields.next())??;
        Some((theorem, fields.filter(|f| !f.is_empty()).collect()))
    };
    Ok(answer.lines().filter_map(line).collect())
}
