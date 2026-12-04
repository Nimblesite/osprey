//! [PROOF-COVERAGE-SUM] Totals across reports: every unit's verified and total
//! lines, and the repository-wide percentage the CI floor applies to.

use crate::gates::read;
use crate::report::{basis_points, percent, Kind, Report};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// The sum of many reports.
#[derive(Debug, Serialize)]
pub struct Total {
    /// Every unit, worst coverage first.
    pub units: Vec<UnitTotal>,
    /// One subtotal per kind present: Rust source, C source and, the figure
    /// that matters most, emitted IR.
    pub kinds: Vec<KindTotal>,
    /// Every proved emitted-IR function, as `<unit> :: <symbol>`, sorted.
    pub ir_proved: Vec<String>,
    /// Code lines in every function body of every unit.
    pub total_lines: u64,
    /// Code lines in verified function bodies.
    pub verified_lines: u64,
    /// `verified_lines / total_lines` in hundredths of a percent.
    pub basis_points: u64,
}

/// The subtotal of one kind of unit.
#[derive(Debug, Serialize)]
pub struct KindTotal {
    /// The kind.
    pub kind: Kind,
    /// Its code lines (IR: instructions).
    pub total_lines: u64,
    /// Its verified code lines.
    pub verified_lines: u64,
    /// Its coverage in hundredths of a percent.
    pub basis_points: u64,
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
    if reports.is_empty() {
        Err("no reports".to_owned())
    } else {
        Ok(reports)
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
#[must_use]
pub fn total(reports: &[Report]) -> Total {
    let mut units: Vec<UnitTotal> = reports.iter().map(unit_total).collect();
    units.sort_by(|a, b| {
        a.basis_points
            .cmp(&b.basis_points)
            .then(b.total_lines.cmp(&a.total_lines))
            .then(a.unit.cmp(&b.unit))
    });
    let total_lines = units.iter().map(|u| u.total_lines).sum();
    let verified_lines = units.iter().map(|u| u.verified_lines).sum();
    let kinds = [Kind::Rust, Kind::C, Kind::Ir]
        .into_iter()
        .filter_map(|kind| kind_total(&units, kind))
        .collect();
    let mut ir_proved: Vec<String> = reports
        .iter()
        .filter(|r| r.kind == Kind::Ir)
        .flat_map(|r| {
            r.functions
                .iter()
                .filter(|f| f.verified())
                .map(move |f| format!("{} :: {}", r.unit, f.name))
        })
        .collect();
    ir_proved.sort();
    ir_proved.dedup();
    Total {
        units,
        kinds,
        ir_proved,
        total_lines,
        verified_lines,
        basis_points: basis_points(verified_lines, total_lines),
    }
}

fn kind_total(units: &[UnitTotal], kind: Kind) -> Option<KindTotal> {
    let of_kind: Vec<&UnitTotal> = units.iter().filter(|u| u.kind == kind).collect();
    let total_lines = of_kind.iter().map(|u| u.total_lines).sum();
    let verified_lines = of_kind.iter().map(|u| u.verified_lines).sum();
    (!of_kind.is_empty()).then(|| KindTotal {
        kind,
        total_lines,
        verified_lines,
        basis_points: basis_points(verified_lines, total_lines),
    })
}

impl Total {
    /// The basis points of `scope`: `all`, or a kind's name.
    #[must_use]
    pub fn scope_points(&self, scope: &str) -> Option<u64> {
        if scope == "all" {
            return Some(self.basis_points);
        }
        self.kinds
            .iter()
            .find(|k| kind_name(k.kind) == scope)
            .map(|k| k.basis_points)
    }
}

fn unit_total(report: &Report) -> UnitTotal {
    UnitTotal {
        unit: report.unit.clone(),
        kind: report.kind,
        functions: report.functions.len(),
        verified_functions: report.functions.iter().filter(|f| f.verified()).count(),
        total_lines: report.total_lines,
        verified_lines: report.verified_lines,
        basis_points: report.basis_points,
    }
}

/// The total as an aligned table, one unit per row, then the overall line.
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
            "{unit:<width$}  {kind:<4}  {functions:>9}  {lines:>13}  {:>6}%",
            percent(points)
        )
    };
    let header = format!(
        "{:<width$}  kind  {:>9}  {:>13}  {:>7}",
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
    let footer = row(
        "TOTAL",
        "",
        "",
        format!("{}/{}", total.verified_lines, total.total_lines),
        total.basis_points,
    );
    let kinds = total.kinds.iter().map(|k| {
        let label = format!("TOTAL {}", scope_label(k.kind));
        row(
            &label,
            kind_name(k.kind),
            "",
            format!("{}/{}", k.verified_lines, k.total_lines),
            k.basis_points,
        )
    });
    let mut lines: Vec<String> = std::iter::once(header)
        .chain(units)
        .chain(kinds)
        .chain(std::iter::once(footer))
        .collect();
    lines.extend(total.kinds.iter().filter(|k| k.kind == Kind::Ir).map(|k| {
        format!(
            "\nEMITTED IR PROVED (the main goal): {}% ({}/{} instructions, {} functions)",
            percent(k.basis_points),
            k.verified_lines,
            k.total_lines,
            total.ir_proved.len()
        )
    }));
    lines.push(String::new());
    lines.join("\n")
}

/// What a kind's subtotal row is called.
const fn scope_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Rust => "Rust source",
        Kind::C => "C source",
        Kind::Ir => "EMITTED IR",
    }
}

/// A kind as reports and floors name it.
#[must_use]
pub const fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Rust => "rust",
        Kind::C => "c",
        Kind::Ir => "ir",
    }
}
