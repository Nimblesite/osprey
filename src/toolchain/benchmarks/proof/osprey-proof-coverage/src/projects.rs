//! [COVERAGE-PER-PROJECT] Holds `coverage-thresholds.json` to the measurement.
//!
//! Each project's node states `formal_verification` with one entry for each
//! kind of score it has ([`crate::figures`]), and `projects.scores` holds what
//! the projects add up to. No project is left out: with nothing proven it says 0.
//!
//! What is proven never goes down, in any project. A total, and a project
//! from [`ENFORCED_POINTS`] up, never loses percent either. Whatever else no
//! longer matches the measurement fails until it is recorded.

use crate::figures::{self, Figure, BUILT, IR, SCORES};
use crate::gates::read;
use crate::report::{basis_points, parse_percent, percent, Report};
use crate::thresholds_model::{Proven, Thresholds};
use std::path::Path;

/// 30.00%: from here up a project never loses percent.
pub const ENFORCED_POINTS: u64 = 3_000;
/// The kinds whose nodes say that a test coverage gate measures the project. A
/// project of theirs that no such gate measures has its node under `<kind>_ungated`.
const GATED: [&str; 2] = ["c_runtime", "packages"];

/// One recorded figure.
#[derive(Debug)]
struct Recorded {
    kind: String,
    name: String,
    score: &'static str,
    points: u64,
    figure: Proven,
}

/// The thresholds file as the measurement needs it.
#[derive(Debug)]
pub struct Record {
    /// Every node, as its kind and name.
    nodes: Vec<(String, String)>,
    figures: Vec<Recorded>,
}

/// The thresholds file at `path`, read through the generated model of
/// `src/toolchain/schemas/coverage.td`.
///
/// # Errors
/// When the file cannot be read or does not match the model, or a figure
/// contradicts itself.
pub fn load(path: &str) -> Result<Record, String> {
    let bad = |e: String| format!("{path}: {e}");
    let thresholds: Thresholds =
        serde_json::from_str(&read(Path::new(path))?).map_err(|e| bad(e.to_string()))?;
    let mut record = Record {
        nodes: Vec::new(),
        figures: Vec::new(),
    };
    for (kind, group) in thresholds.projects {
        for (name, project) in group {
            let stated = project.formal_verification.unwrap_or_default();
            for (score, figure) in [
                (BUILT, stated.correct_by_construction),
                (IR, stated.ir_to_lean),
            ] {
                if let Some(figure) = figure {
                    let at = at(&kind, &name, score);
                    let points = consistent(&figure).map_err(|e| bad(format!("{at}: {e}")))?;
                    let (kind, name) = (kind.clone(), name.clone());
                    record.figures.push(Recorded {
                        kind,
                        name,
                        score,
                        points,
                        figure,
                    });
                }
            }
            record.nodes.push((kind.clone(), name));
        }
    }
    Ok(record)
}

/// The figure's percentage, when it is what its two counts give.
fn consistent(figure: &Proven) -> Result<u64, String> {
    let points = parse_percent(&figure.percent.to_string())?;
    let counted = basis_points(figure.proven, figure.total);
    if figure.proven > figure.total || points != counted {
        return Err(format!(
            "{} of {} is not {}%",
            figure.proven, figure.total, figure.percent
        ));
    }
    let names = figure.names.as_deref().unwrap_or_default();
    if names
        .windows(2)
        .any(|pair| matches!(pair, [a, b] if a >= b))
    {
        return Err("names is not a sorted list of distinct names".to_owned());
    }
    Ok(points)
}

fn at(kind: &str, name: &str, score: &str) -> String {
    format!("projects.{kind}.{name}.formal_verification.{score}")
}

impl Record {
    fn has(&self, kind: &str, name: &str) -> bool {
        self.nodes.iter().any(|(k, n)| k == kind && n == name)
    }
}

/// Every total and every project's figures, each under the node it belongs to.
///
/// # Errors
/// When a C library's sources cannot be read.
pub fn measure(record: &Record, reports: &[Report]) -> Result<Vec<Figure>, String> {
    let libraries: Vec<String> = record
        .nodes
        .iter()
        .filter(|(kind, _)| kind == "c_runtime")
        .map(|(_, name)| name.clone())
        .collect();
    let mut projects = figures::projects(reports, &libraries)?;
    let mut all = figures::totals(&projects);
    for figure in &mut projects {
        if GATED.contains(&figure.kind.as_str()) && !record.has(&figure.kind, &figure.name) {
            figure.kind.push_str("_ungated");
        }
    }
    all.append(&mut projects);
    Ok(all)
}

/// Every way `measured` and the thresholds file disagree.
#[must_use]
pub fn failures(file: &str, record: &Record, measured: &[Figure]) -> Vec<String> {
    let same =
        |r: &Recorded, m: &Figure| r.kind == m.kind && r.name == m.name && r.score == m.score;
    let gone = record
        .figures
        .iter()
        .filter(|r| !measured.iter().any(|m| same(r, m)))
        .map(|r| {
            format!(
                "{} is recorded, but no report measures it",
                at(&r.kind, &r.name, r.score)
            )
        });
    measured
        .iter()
        .flat_map(|now| {
            let at = at(&now.kind, &now.name, now.score);
            record.figures.iter().find(|r| same(r, now)).map_or_else(
                || {
                    vec![format!(
                        "{at} is missing from {file}: it is {}; record it",
                        now.shown()
                    )]
                },
                |r| held(&at, r, now),
            )
        })
        .chain(gone)
        .collect()
}

fn held(at: &str, recorded: &Recorded, now: &Figure) -> Vec<String> {
    let was = &recorded.figure;
    let change = |what: &str, then: &str| {
        let before = format!(
            "{} of {}, {}%",
            was.proven,
            was.total,
            percent(recorded.points)
        );
        format!("{at} {what} {} (recorded {before}): {then}", now.shown())
    };
    let never_falls = now.kind == SCORES || recorded.points >= ENFORCED_POINTS;
    let mut failures = Vec::new();
    if now.proven < was.proven {
        failures.push(change(
            "LOST PROOFS, now",
            "restore them, never lower the figure",
        ));
    } else if now.basis_points < recorded.points && never_falls {
        failures.push(change("fell to", "it only goes up; prove more code"));
    } else if now.proven > was.proven || now.basis_points != recorded.points {
        failures.push(change("is now", "record it with proof-coverage-record"));
    }
    let names = was.names.as_deref().unwrap_or_default();
    let lost = names.iter().filter(|n| !now.names.contains(n));
    let gained = now.names.iter().filter(|n| !names.contains(n));
    failures.extend(
        lost.map(|n| format!("{at} PROOF LOST: {n} is no longer proven; restore its proof")),
    );
    failures.extend(
        gained.map(|n| format!("{at} has a new proof, {n}: record it with proof-coverage-record")),
    );
    failures
}
