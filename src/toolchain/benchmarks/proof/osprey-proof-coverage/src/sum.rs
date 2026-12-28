//! [PROOF-COVERAGE-SUM] Every unit's verified and total lines, then the
//! scores. There is no figure over everything: different scores are never added.

use crate::figures::{self, Figure};
use crate::gates::read;
use crate::report::{percent, Kind, Report};
use crate::units::OUTSIDE;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// Many reports, unit by unit, and what they score.
#[derive(Debug, Serialize)]
pub struct Total {
    /// Every unit, worst coverage first.
    pub units: Vec<UnitTotal>,
    /// The totals, one for each kind of score.
    pub scores: Vec<Figure>,
    /// The totals and what is in none of them, as text.
    #[serde(skip)]
    summary: String,
}

/// One unit's line in the total.
#[derive(Debug, Serialize)]
pub struct UnitTotal {
    /// The unit's name.
    pub unit: String,
    /// What it was measured from.
    pub kind: Kind,
    /// Its functions, and how many are verified.
    pub functions: usize,
    /// Its verified functions.
    pub verified_functions: usize,
    /// Its code lines.
    pub total_lines: u64,
    /// Its verified code lines.
    pub verified_lines: u64,
    /// Its coverage in hundredths of a percent.
    pub basis_points: u64,
}

/// Every report named by `paths`: a `.json` file, or a directory of them.
///
/// # Errors
/// When a path cannot be read, a report does not parse, or two reports
/// measure the same unit (it would be counted twice).
pub fn load(paths: &[PathBuf]) -> Result<Vec<Report>, String> {
    let mut reports: Vec<Report> = Vec::new();
    for file in paths.iter().flat_map(|p| report_files(p)) {
        let report: Report =
            serde_json::from_str(&read(&file)?).map_err(|e| format!("{}: {e}", file.display()))?;
        if reports.iter().any(|r| r.unit == report.unit) {
            return Err(format!(
                "{}: unit {} is already counted",
                file.display(),
                report.unit
            ));
        }
        reports.push(report.recomputed());
    }
    let first = reports.first().ok_or("no reports")?;
    match reports.iter().find(|r| r.run != first.run) {
        Some(other) => Err(format!(
            "{} is from the run {:?} and {} from {:?}: one run gives one score",
            first.unit, first.run, other.unit, other.run
        )),
        None => Ok(reports),
    }
}

fn report_files(path: &Path) -> Vec<PathBuf> {
    if !path.is_dir() {
        return vec![path.to_path_buf()];
    }
    let mut files: Vec<PathBuf> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    files
}

/// The total of `reports`.
///
/// # Errors
/// When a C library's sources cannot be read.
pub fn total(reports: &[Report]) -> Result<Total, String> {
    let projects = figures::projects(reports, &[])?;
    let mut units: Vec<UnitTotal> = reports.iter().map(unit_total).collect();
    units.sort_by(|a, b| {
        a.basis_points
            .cmp(&b.basis_points)
            .then(b.total_lines.cmp(&a.total_lines))
            .then(a.unit.cmp(&b.unit))
    });
    Ok(Total {
        units,
        scores: figures::totals(&projects),
        summary: figures::text(&projects, reports),
    })
}

fn unit_total(report: &Report) -> UnitTotal {
    UnitTotal {
        unit: report.unit.clone(),
        kind: report.kind,
        functions: report
            .functions
            .iter()
            .filter(|f| f.name != OUTSIDE)
            .count(),
        verified_functions: report.functions.iter().filter(|f| f.verified()).count(),
        total_lines: report.total_lines,
        verified_lines: report.verified_lines,
        basis_points: report.basis_points,
    }
}

/// The total as an aligned table, one unit per row, then the scores.
#[must_use]
pub fn table(total: &Total) -> String {
    let width = total
        .units
        .iter()
        .map(|u| u.unit.len())
        .max()
        .unwrap_or(0)
        .max(18);
    let row = |unit: &str, kind: &str, functions: &str, lines: String, points: u64| {
        format!(
            "{unit:<width$}  {kind:<7}  {functions:>9}  {lines:>13}  {:>6}%",
            percent(points)
        )
    };
    let header = format!(
        "{:<width$}  kind     {:>9}  {:>13}  {:>7}",
        "unit", "functions", "lines", "proved"
    );
    let units = total.units.iter().map(|u| {
        let functions = format!("{}/{}", u.verified_functions, u.functions);
        row(
            &u.unit,
            kind_name(u.kind),
            &functions,
            format!("{}/{}", u.verified_lines, u.total_lines),
            u.basis_points,
        )
    });
    let mut lines: Vec<String> = std::iter::once(header).chain(units).collect();
    lines.push(String::new());
    lines.push(total.summary.clone());
    lines.join("\n")
}

/// A kind as reports and floors name it.
#[must_use]
pub const fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Rust => "rust",
        Kind::C => "c",
        Kind::Ir => "ir",
        Kind::Osprey => "osprey",
        Kind::Feature => "feature",
        Kind::Editor => "editor",
    }
}
