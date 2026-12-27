//! [PROOF-COVERAGE-TABLE] What a run is read by: the commit, then every score, each measured or
//! `NOT MEASURED` with the reason, and under each why the rest does not count.
//!
//! Constructed and proven are scores of their own. Constructed is shipped code that
//! the generator writes from a Lean definition, and says nothing about proofs.

use crate::evidence;
use crate::features;
use crate::figures::{self, Figure, BUILT, IR};
use crate::gates::{self, Target};
use crate::generated::{GENERATED_FROM, PACKAGES};
use crate::kinds::{self, Judged};
use crate::manifest::{waiting, PROVES_SOURCE};
use crate::report::{Function, Kind, Report};
use crate::steps::{Steps, COMPILED, GENERATED};
use crate::{cli, sum};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Where a complete run writes its reports.
const REPORTS: &str = "target/proof/coverage";

/// One row of the table.
struct Row {
    shown: &'static str,
    /// The total's name and kind of score in [`figures::totals`].
    total: (&'static str, &'static str),
    /// The reports that it is made of.
    kind: Kind,
}

const ROWS: [Row; 5] = [
    Row {
        shown: "Compiler, generated from Lean",
        total: ("compiler", BUILT),
        kind: Kind::Rust,
    },
    Row {
        shown: "C runtime, generated from Lean",
        total: ("c_runtime", BUILT),
        kind: Kind::C,
    },
    Row {
        shown: "Osprey packages, generated from Lean",
        total: ("packages", BUILT),
        kind: Kind::Osprey,
    },
    Row {
        shown: "C runtime, emitted IR",
        total: ("c_runtime", IR),
        kind: Kind::C,
    },
    Row {
        shown: "Language features, emitted IR",
        total: ("language_features", IR),
        kind: Kind::Feature,
    },
];

/// What a run found, as far as it got.
struct Measured {
    reports: Vec<Report>,
    totals: Vec<Figure>,
    /// Every theorem with the row it belongs to; none for an example program's.
    judged: Vec<(Option<usize>, Judged)>,
}

/// The table for the run under way or the last one, and whether every score in it is measured.
///
/// # Errors
/// When git cannot say which commit this is.
pub fn of(repo: &Path) -> Result<(String, bool), String> {
    let steps = Steps::load(repo);
    let missing = ROWS.each_ref().map(|row| {
        steps.missing(if row.total.1 == IR {
            &COMPILED
        } else {
            &GENERATED
        })
    });
    let measured = if missing.iter().any(Option::is_none) {
        measured(repo, steps.missing(&COMPILED).is_none())
    } else {
        Err(String::new())
    };
    let mut lines = vec![commit(repo)?, String::new()];
    let mut whole = true;
    for (at, row) in ROWS.iter().enumerate() {
        let why = missing.get(at).cloned().flatten();
        let unread = measured.as_ref().err().cloned();
        let section = match (why.or(unread), &measured) {
            (None, Ok(found)) => {
                section(row, at, found).ok_or_else(|| "the run wrote no report of it".to_owned())
            }
            (why, _) => Err(why.unwrap_or_default()),
        };
        whole = whole && section.is_ok();
        lines.extend(
            section.unwrap_or_else(|why| vec![format!("{}: NOT MEASURED: {why}", row.shown)]),
        );
        lines.push(String::new());
    }
    if let Ok(found) = &measured {
        lines.extend(rejected(found));
    }
    lines.push(format!(
        "In no score: waiting to generate code: {} files",
        waiting(repo)
    ));
    lines.push("CONSTRUCTED: shipped code that the generator writes from a Lean definition, proven or not. PROVEN: the part whose proofs count. No figure here is added to another.".to_owned());
    Ok((lines.join("\n") + "\n", whole))
}

fn measured(repo: &Path, compiled: bool) -> Result<Measured, String> {
    let reports = sum::load(&[repo.join(REPORTS)])?;
    let run = evidence::run(repo)?;
    if reports.iter().any(|r| r.run != run) {
        return Err(format!("{REPORTS} is from another run"));
    }
    let gates = gates::load(repo)?;
    let judged = if compiled {
        kinds::judge(repo, &gates)?
    } else {
        kinds::judge_generated(repo)?
    };
    let tied = features::tied_gates(repo)?;
    let place = |one: &Judged| {
        let total = if one.kind == PROVES_SOURCE {
            match one.held_against.as_str() {
                file if file.starts_with(PACKAGES) => ("packages", BUILT),
                file if file.starts_with(cli::RUNTIME_DIR) => ("c_runtime", BUILT),
                _ => ("compiler", BUILT),
            }
        } else {
            let gate = gates.iter().find(|g| g.modules.contains(&one.file))?;
            match &gate.target {
                Target::Runtime { .. } => ("c_runtime", IR),
                Target::Program { .. } if tied.contains(&gate.name) => ("language_features", IR),
                Target::Program { .. } => return None,
            }
        };
        ROWS.iter().position(|row| row.total == total)
    };
    let judged = judged.into_iter().map(|one| (place(&one), one)).collect();
    let totals = figures::totals(&figures::projects(&reports, &[])?);
    Ok(Measured {
        reports,
        totals,
        judged,
    })
}

/// A measured score, then why the rest does not count. Nothing without a report of it.
fn section(row: &Row, at: usize, found: &Measured) -> Option<Vec<String>> {
    let functions: Vec<&Function> = found
        .reports
        .iter()
        .filter(|r| r.kind == row.kind)
        .flat_map(|r| &r.functions)
        .filter(|f| !f.name.starts_with("#define "))
        .collect();
    let total = found
        .totals
        .iter()
        .find(|t| (t.name.as_str(), t.score) == row.total)?;
    let mut lines = vec![format!("{}:", row.shown)];
    if row.total.1 == BUILT {
        lines.push(format!(
            "  CONSTRUCTED {}",
            figures::constructed(row.kind, &functions).shown()
        ));
    }
    lines.push(format!("  PROVEN      {}", total.shown()));
    let mut reasons = BTreeMap::new();
    let (mut count, mut all) = (0_usize, 0_usize);
    let mine = found.judged.iter().filter(|(place, _)| *place == Some(at));
    for (_, one) in mine.filter(|(_, one)| !one.is_step()) {
        all = all.saturating_add(1);
        match one.reason() {
            None => count = count.saturating_add(1),
            Some(why) => tally(&mut reasons, why.shown()),
        }
    }
    lines.push(format!("  theorems that count: {count} of {all}"));
    lines.extend(shown("theorems that don't", &reasons));
    let mut lacks = BTreeMap::new();
    for function in &functions {
        if let Some(why) = lack(row, function) {
            tally(&mut lacks, why);
        }
    }
    lines.extend(shown(unproven(row), &lacks));
    Some(lines)
}

/// What the second list under a score is a list of.
fn unproven(row: &Row) -> &'static str {
    match row.kind {
        Kind::Feature => "features not proven",
        _ if row.total.1 == BUILT => "constructed functions not proven",
        _ => "functions with a proof that doesn't count",
    }
}

/// Why `function` is not proven, when there is more to say than that nobody tried.
fn lack<'a>(row: &Row, function: &'a Function) -> Option<&'a str> {
    let generated = function
        .proofs
        .iter()
        .any(|p| p.starts_with(GENERATED_FROM));
    if row.total.1 == BUILT {
        return (function.runs && !generated).then_some(function.lacks.as_str());
    }
    if function.verified() || function.runs {
        None
    } else if !function.forms.is_empty() {
        Some("proven only in some of their forms")
    } else if !function.other_build.is_empty() {
        Some("proven for another compiler or build than the one that ships")
    } else if !function.refused.is_empty() {
        Some("no break shows what the proof says, or it describes a call")
    } else {
        (!function.picked.is_empty()).then_some("only for picked inputs, or not signed")
    }
}

fn tally<'a>(counts: &mut BTreeMap<&'a str, usize>, why: &'a str) {
    let count = counts.entry(why).or_default();
    *count = count.saturating_add(1);
}

/// `name: 3 one reason, 1 another`, the most common first, or nothing.
fn shown(name: &str, counts: &BTreeMap<&str, usize>) -> Option<String> {
    let mut sorted: Vec<(&&str, &usize)> = counts.iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let list: Vec<String> = sorted
        .into_iter()
        .map(|(why, count)| format!("{count} {why}"))
        .collect();
    (!list.is_empty()).then(|| format!("  {name}: {}", list.join("; ")))
}

/// Every signature that this run rejects, by name.
fn rejected(found: &Measured) -> Vec<String> {
    let mut lines: Vec<String> = found
        .judged
        .iter()
        .filter(|(_, one)| !one.is_step())
        .flat_map(|(_, one)| {
            let name = |why: &String| format!("  {}: {why}", one.full);
            one.standing.rejected.iter().map(name)
        })
        .collect();
    lines.sort();
    lines.dedup();
    if !lines.is_empty() {
        lines.insert(0, "Signatures rejected in this run:".to_owned());
        lines.push(String::new());
    }
    lines
}

/// The commit, and whether the run was about something else than it.
fn commit(repo: &Path) -> Result<String, String> {
    let commit = git(repo, "HEAD")?;
    let tree = git(repo, "HEAD^{tree}")?;
    let run = evidence::run(repo).unwrap_or_default();
    let also = match run.split_whitespace().next() {
        None => ". There is no run",
        Some(code) if code != tree => ", with changes that are in no commit",
        Some(_) => "",
    };
    Ok(format!("Commit {commit}{also}"))
}

fn git(repo: &Path, revision: &str) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", revision])
        .output()
        .map_err(|e| format!("git rev-parse: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}
