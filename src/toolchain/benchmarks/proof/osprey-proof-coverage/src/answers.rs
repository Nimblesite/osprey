//! [PROOF-GUARD-KIND] The proof guard's answer to what each theorem is about.
//! The marker in the manifest is only a claim; `Audit.lean` asks Lean and
//! writes `<Module>.answer` during the module's own proof run. A score counts a
//! theorem only when that answer names the function, so a model with the wrong
//! marker, or a proof that names real code without depending on it, adds nothing.

use crate::any_input::Settled;
use crate::evidence;
use crate::gates::Gate;
use std::path::Path;

/// Where the proof runs in CI write their answers (`PROOF_LEMMAS` in
/// `scripts/make/proof.mk`).
pub const ANSWER_DIR: &str = "target/proof/lemmas";

/// `gates` with only the settled functions that the guard's answers confirm.
///
/// # Errors
/// When a module with a theorem to count has no answer.
pub fn confirmed(repo: &Path, gates: Vec<Gate>) -> Result<Vec<Gate>, String> {
    gates
        .into_iter()
        .map(|gate| {
            let mut settled = Vec::new();
            for one in gate.settled {
                let file = format!("{ANSWER_DIR}/{}.answer", one.module);
                let answer = evidence::read(repo, &file).map_err(|e| {
                    format!("{}: no answer from the proof guard on what {} is about; run the proof gates first ({e})", gate.name, one.module)
                })?;
                if answer.lines().any(|line| confirms(line, &one)) {
                    settled.push(one);
                }
            }
            Ok(Gate { settled, ..gate })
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

/// Every theorem of the proof file `module` that the guard found sound and about
/// the code, with its namespace.
///
/// # Errors
/// When the guard has not answered in this run.
pub fn about(repo: &Path, module: &str) -> Result<Vec<String>, String> {
    let answer = evidence::read(repo, &format!("{ANSWER_DIR}/{module}.answer"))
        .map_err(|e| format!("no answer from the proof guard on what {module} is about: {e}"))?;
    let mut fields = answer.lines().map(|line| line.split('\t'));
    let theorem = |mut line: std::str::Split<'_, char>| {
        (line.next() == Some("about")).then(|| line.next().map(str::to_owned))?
    };
    Ok(fields.by_ref().filter_map(theorem).collect())
}
