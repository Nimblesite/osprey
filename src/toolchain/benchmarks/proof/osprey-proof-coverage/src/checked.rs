//! [PROOF-COVERAGE-CHECKED] A proof enters a score only once somebody other than
//! its author has tried to break it. [`CHECKED`] names each one that passed, the
//! very text that was checked, and what the theorem does not say. A proof with
//! no line, or whose text has changed since, stays in its total as unproven.

use crate::gates::read;
use crate::report::{Kind, Report};
use std::collections::BTreeMap;
use std::path::Path;

/// `item | fingerprint | what it does not say`; `#` starts a comment. An item is
/// a function, a language feature, or the Lean file that code is generated from.
pub const CHECKED: &str = "scripts/proof/checked-proofs.txt";

struct Passed {
    fingerprint: String,
    limits: String,
    used: bool,
}

/// `reports` with every proof that no independent check has passed in no score,
/// and the limits of each one that counts beside it. An example program raises
/// no score, so nothing is asked of it.
///
/// # Errors
/// When the list or a proof cannot be read, a line does not say what its proof
/// leaves out, or a line names nothing that is measured.
pub fn only(repo: &Path, reports: Vec<Report>) -> Result<Vec<Report>, String> {
    let mut passed = passed(&read(&repo.join(CHECKED))?)?;
    let mut held = Vec::new();
    for mut report in reports {
        for function in &report.functions {
            for item in [&function.name, &function.file] {
                if let Some(line) = passed.get_mut(item) {
                    line.used = true;
                }
            }
        }
        if report.kind != Kind::Ir {
            for function in report.functions.iter_mut().filter(|f| f.verified()) {
                let fingerprint = fingerprint(repo, &function.proven_in)?;
                let item = [&function.name, &function.file]
                    .into_iter()
                    .find(|item| passed.contains_key(*item))
                    .and_then(|item| passed.get(item));
                if let Some(line) = item.filter(|line| line.fingerprint == fingerprint) {
                    function.limits.clone_from(&line.limits);
                    continue;
                }
                function.waits_for = format!("{} | {fingerprint}", function.item());
                function.held_back.append(&mut function.proofs);
            }
        }
        held.push(report.recomputed());
    }
    passed
        .iter()
        .find(|(_, p)| !p.used)
        .map_or(Ok(held), |(item, _)| {
            Err(format!(
                "{CHECKED}: nothing called {item} is measured; delete the line"
            ))
        })
}

fn passed(list: &str) -> Result<BTreeMap<String, Passed>, String> {
    let mut found = BTreeMap::new();
    for line in list
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    {
        // The feature `|| bool` holds the separator, so the fields count from the end.
        let mut fields = line.rsplitn(3, " | ").map(str::trim);
        let (limits, fingerprint, item) = (fields.next(), fields.next(), fields.next());
        let (Some(limits), Some(fingerprint), Some(item)) = (limits, fingerprint, item) else {
            return Err(format!(
                "{CHECKED}: not `item | fingerprint | limits`: {line}"
            ));
        };
        if limits.split_whitespace().count() < LEAST_WORDS {
            return Err(format!(
                "{CHECKED}: {item} does not say what its proof leaves out"
            ));
        }
        let one = Passed {
            fingerprint: fingerprint.to_owned(),
            limits: limits.to_owned(),
            used: false,
        };
        if found.insert(item.to_owned(), one).is_some() {
            return Err(format!("{CHECKED} names {item} twice"));
        }
    }
    Ok(found)
}

/// The fewest words that say what a proof leaves out.
const LEAST_WORDS: usize = 3;

/// 64-bit FNV-1a of the text of `files`: it notices a change, whoever makes it,
/// and does not have to withstand somebody who edits the list as well.
fn fingerprint(repo: &Path, files: &[String]) -> Result<String, String> {
    const START: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = START;
    for file in files {
        for byte in read(&repo.join(file))?.bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(PRIME);
        }
    }
    Ok(format!("{hash:016x}"))
}
