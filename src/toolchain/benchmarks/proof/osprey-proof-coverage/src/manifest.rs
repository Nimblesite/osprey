//! [PROOF-COVERAGE-KINDS] What each proof file is about, from the proof guard's
//! manifest: the one list that says which proofs may enter the score.

use crate::gates::read;
use std::path::Path;

/// The proof guard's manifest: `path | kind | evidence | runner` per line.
pub const MANIFEST: &str = "scripts/proof/proof-guard/manifest.txt";
/// Lean that ships: `osprey math` generates a package's code from it.
pub const SOURCE: &str = "source";
/// Theorems about a [`SOURCE`] file.
pub const PROVES_SOURCE: &str = "proves-source";
/// Theorems about the IR the compiler or Clang emits for shipped code.
pub const PROVES_IR: &str = "proves-ir";

/// One line of the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The proof file, relative to the repository root, or `file#theorem` for one
    /// theorem that is another type than its file.
    pub path: String,
    /// What it is: [`SOURCE`], [`PROVES_IR`], `explains`...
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
        (Some(path), Some(kind), Some(evidence)) => Ok(Entry {
            path,
            kind,
            evidence,
        }),
        _ => Err(format!("{MANIFEST}: not `path | kind | evidence`: {line}")),
    }
}

/// Holds only when `path` is a file of theorems about emitted IR.
///
/// # Errors
/// When the manifest calls it anything else, or does not list it.
pub fn require_ir_proof(entries: &[Entry], path: &str) -> Result<(), String> {
    match entries.iter().find(|e| e.path == path) {
        Some(e) if e.kind == PROVES_IR => Ok(()),
        Some(e) => Err(format!(
            "{path} is `{}`, not `{PROVES_IR}`: only theorems about emitted IR count here",
            e.kind
        )),
        None => Err(format!("{path} has no line in {MANIFEST}")),
    }
}
