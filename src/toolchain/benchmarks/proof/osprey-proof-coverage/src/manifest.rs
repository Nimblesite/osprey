//! [PROOF-COVERAGE-KINDS] What each proof file is about, from the proof guard's
//! manifest: the one list that says which proofs may enter the score.

use crate::gates::read;
use std::path::Path;

/// The proof guard's manifest: `path | kind | evidence | runner` per line.
pub const MANIFEST: &str = "scripts/proof/proof-guard/manifest.txt";
/// Lean that ships: `osprey math` generates a package's code from it.
pub const SOURCE: &str = "source";
/// The words that once said in the manifest what a proof is.
const TYPED: [&str; 3] = ["proves-source", "proves-ir", "explains"];
/// The one word for a file of theorems. Nobody types in what a proof is: it is
/// explanatory until a run promotes its theorems [PROOF-GUARD-KIND].
pub const PROOF: &str = "proof";
/// A [`PROOF`] that is held against a [`SOURCE`] file.
pub const PROVES_SOURCE: &str = "proof against a source";
/// A [`PROOF`] that is held against the IR the compiler or Clang emits for shipped code.
pub const PROVES_IR: &str = "proof against IR";
/// A [`PROOF`] that is held against nothing: a document shows it.
pub const SHOWN: &str = "proof against nothing";

/// Definitions that code can still be generated from. No score reads them [PROOF-GUARD-WAITING].
pub const WAITING: &str = "src/toolchain/benchmarks/proof/waiting/";

/// One line of the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The proof file, relative to the repository root.
    pub path: String,
    /// What it is: [`SOURCE`], `lemmas`... and what a [`PROOF`] is held against.
    pub kind: String,
    /// What ties it to shipped code.
    pub evidence: String,
}

/// Every line of the manifest.
///
/// # Errors
/// When it cannot be read or a line has fewer than three fields.
pub fn load(repo: &Path) -> Result<Vec<Entry>, String> {
    read(&repo.join(MANIFEST))?
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(entry)
        .collect()
}

fn entry(line: &str) -> Result<Entry, String> {
    let mut fields = line.split('|').map(|field| field.trim().to_owned());
    match (fields.next(), fields.next(), fields.next()) {
        (Some(path), _, _) if path.starts_with(WAITING) => Err(format!(
            "{MANIFEST}: {path} waits to generate code, so it is in no list and no score"
        )),
        (Some(path), Some(kind), Some(evidence)) => Ok(Entry {
            kind: against(kind, &evidence)?,
            path,
            evidence,
        }),
        _ => Err(format!("{MANIFEST}: not `path | kind | evidence`: {line}")),
    }
}

/// How many Lean files wait to generate code.
#[must_use]
pub fn waiting(repo: &Path) -> usize {
    let files = std::fs::read_dir(repo.join(WAITING));
    let names = files.into_iter().flatten().flatten().map(|f| f.path());
    names
        .filter(|path| path.extension().is_some_and(|e| e == "lean"))
        .count()
}

/// What a proof is held against follows from its evidence. That only says how to
/// question it, never what the answer is.
fn against(kind: String, evidence: &str) -> Result<String, String> {
    let ends = |extension: &str| {
        Path::new(evidence)
            .extension()
            .is_some_and(|e| e == extension)
    };
    let held = if TYPED.contains(&kind.as_str()) {
        return Err(format!(
            "{MANIFEST}: `{kind}` is typed in by hand. Write `{PROOF}`: only a run says what a proof is"
        ));
    } else if kind != PROOF {
        &kind
    } else if ends("lean") {
        PROVES_SOURCE
    } else if ends("md") {
        SHOWN
    } else {
        PROVES_IR
    };
    Ok(held.to_owned())
}

/// Holds only when `path` is a file of theorems about emitted IR.
///
/// # Errors
/// When the manifest calls it anything else, or does not list it.
pub fn require_ir_proof(entries: &[Entry], path: &str) -> Result<(), String> {
    match entries.iter().find(|e| e.path == path) {
        Some(e) if e.kind == PROVES_IR => Ok(()),
        Some(e) => Err(format!(
            "{path} is a {}, not a {PROVES_IR}: only theorems about emitted IR count here",
            e.kind
        )),
        None => Err(format!("{path} has no line in {MANIFEST}")),
    }
}
