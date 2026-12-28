//! The note that a proof file opens with while one of its theorems does not count
//! [PROOF-GUARD-KIND]. There is one for each thing that such a file can be, so a
//! file over code that is generated, or about emitted IR, is not called a file
//! that only explains. No theorem in a file with a note counts:
//! the build fails on one that does, so a note raises no score.

use crate::gates::read;
use crate::manifest::{self, Entry};
use std::path::Path;

/// Of a file that proves nothing about code that ships.
pub const EXPLANATORY: &str = "FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION";
/// Of a file over a Lean source that the shipped code is generated from.
pub const CONSTRUCTED: &str = "CONSTRUCTED, NOT YET PROVEN";
/// Of a file about the IR that the compiler or the C runtime emits.
pub const EMITTED_IR: &str = "IR PROOF, NOT COUNTED YET";
/// Within how many lines a note stands.
const OPENING: usize = 10;

/// The note that `text` opens with.
#[must_use]
pub fn opens_with(text: &str) -> Option<&'static str> {
    text.lines().take(OPENING).find_map(|line| {
        [EXPLANATORY, CONSTRUCTED, EMITTED_IR]
            .into_iter()
            .find(|note| line.contains(note))
    })
}

/// The note that fits the file of `entry`, by what it is held against. The list
/// of proofs works that out from the evidence, so no run is needed: a `.lean`
/// source is one that shipped code is built from, and a script emits IR.
#[must_use]
pub fn due(entry: &Entry) -> &'static str {
    match entry.kind.as_str() {
        manifest::PROVES_IR => EMITTED_IR,
        manifest::PROVES_SOURCE => CONSTRUCTED,
        _ => EXPLANATORY,
    }
}

/// Every proof file that opens with a note which does not fit it.
///
/// # Errors
/// When the list of proofs or one of its files cannot be read.
pub fn misfits(repo: &Path) -> Result<Vec<String>, String> {
    let mut misfits = Vec::new();
    for entry in manifest::load(repo)? {
        if ![manifest::PROVES_SOURCE, manifest::PROVES_IR].contains(&entry.kind.as_str()) {
            continue;
        }
        let Some(found) = opens_with(&read(&repo.join(&entry.path))?) else {
            continue;
        };
        let due = due(&entry);
        if found != due {
            misfits.push(format!(
                "{}: opens with `{found}`, and it is `{due}`",
                entry.path
            ));
        }
    }
    Ok(misfits)
}
