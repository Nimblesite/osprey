//! [COVERAGE-PER-PROJECT] Each project's own formal verification figures,
//! read from and measured for every node of `coverage-thresholds.json`.
//!
//! A node states `formal_verification` with up to two figures: `code`, the
//! share of the project's own source a kernel-checked proof covers (a Rust
//! crate by its report; a C library by its source plus every runtime header
//! it includes, as gcov counts it; an Osprey package by the code generated from
//! proven definitions), and `ir`, the share of the IR the project
//! generates that `ir_lean` proves, with `ir_proved` naming each proved
//! symbol. A node where heavy verification does not pay off states
//! `formal_verification_exempt` with the reason instead; a node with neither
//! is refused. A figure of a kind nothing measures yet (a package's IR)
//! records 0; a figure of a kind that is measured (Rust, C and package code,
//! emitted IR) with no report is an error, never a pass.
//!
//! `projects.scores` holds the repository's two scores, `compiler` and
//! `emitted_ir`, each on its own and always held exactly [PROOF-COVERAGE-SCORES].
//!
//! For a project, from [`ENFORCED_POINTS`] up a figure is held exactly (below fails, above
//! fails until written in); below it the figure is reported, never failed.

use crate::gates::read;
use crate::generated::PACKAGES;
use crate::report::{parse_percent, percent, Kind, Report};
use crate::scores::{self, Score};
use crate::thresholds_model::{FormalVerification, Project, Thresholds};
use crate::units;
use serde::Serialize;
use std::path::Path;

/// 30.00%: from here up a figure is held exactly by CI.
pub const ENFORCED_POINTS: u64 = 3_000;
/// The key of a project's figures.
const FIGURES: &str = "formal_verification";
/// The key of the reason a project is not formally verified.
const EXEMPT: &str = "formal_verification_exempt";
/// The figure for the project's own source.
const CODE: &str = "code";
/// The figure for the IR the project generates.
const IR: &str = "ir";
/// The proved symbols of the project's IR.
const IR_PROVED: &str = "ir_proved";
/// The project kind whose nodes are emitted-IR programs.
const EMITTED_IR: &str = "emitted_ir";
/// The project kind whose nodes are the two scores.
const SCORES: &str = "scores";
/// The node of the compiler score, a [`CODE`] figure.
const COMPILER: &str = "compiler";
/// What a C library's root source may be.
const C_ROOTS: [&str; 3] = ["c", "m", "h"];

/// One committed figure of one project.
#[derive(Debug)]
pub struct Floor {
    kind: String,
    name: String,
    /// [`CODE`] or [`IR`].
    figure: &'static str,
    points: u64,
    ir_proved: Vec<String>,
}

/// One measured figure of one project.
#[derive(Debug, Serialize)]
pub struct Measured {
    /// `projects.<kind>` in the thresholds file.
    pub kind: String,
    /// The project's node name.
    pub name: String,
    /// `code` or `ir`.
    pub figure: &'static str,
    /// Its proved share, in hundredths of a percent.
    pub basis_points: u64,
    /// The proved IR symbols (an `ir` figure only).
    pub ir_proved: Vec<String>,
}

/// Every committed figure in the thresholds file at `path`, read through the
/// generated model of `src/toolchain/schemas/coverage.td`.
///
/// # Errors
/// When the file cannot be read or does not match the model, a node states
/// neither figures nor an exemption, or a figure or `ir_proved` list is malformed.
pub fn floors(path: &str) -> Result<Vec<Floor>, String> {
    let bad = |e: String| format!("{path}: {e}");
    let thresholds: Thresholds =
        serde_json::from_str(&read(Path::new(path))?).map_err(|e| bad(e.to_string()))?;
    let mut floors = Vec::new();
    for (kind, group) in &thresholds.projects {
        for (name, project) in group {
            floors.extend(node_floors(kind, name, project).map_err(&bad)?);
        }
    }
    Ok(floors)
}

fn node_floors(kind: &str, name: &str, project: &Project) -> Result<Vec<Floor>, String> {
    let at = format!("projects.{kind}.{name}");
    match (
        &project.formal_verification,
        &project.formal_verification_exempt,
    ) {
        (Some(_), Some(_)) => Err(format!("{at} has both {FIGURES} and {EXEMPT}; keep one")),
        (None, Some(_)) if kind == EMITTED_IR || kind == SCORES => Err(format!(
            "{at} has no {FIGURES}: a score and an emitted-IR program always record theirs"
        )),
        (None, Some(why)) if !why.trim().is_empty() => Ok(Vec::new()),
        (None, Some(_)) => Err(format!("{at}.{EXEMPT} must give the reason")),
        (None, None) => Err(format!(
            "{at} has no {FIGURES}: record its code and IR figures, or {EXEMPT} with the reason"
        )),
        (Some(figures), None) => figures_of(kind, name, &at, figures),
    }
}

fn figures_of(
    kind: &str,
    name: &str,
    at: &str,
    figures: &FormalVerification,
) -> Result<Vec<Floor>, String> {
    let ir_proved = match (figures.ir, &figures.ir_proved) {
        (Some(_), Some(list)) => proved_list(list)
            .ok_or_else(|| format!("{at}.{FIGURES}.{IR_PROVED} is not a sorted list of distinct symbols (the program is the node, so no `<unit> :: `)"))?,
        (Some(_), None) => return Err(format!("{at}.{FIGURES} has {IR} but no {IR_PROVED}")),
        (None, Some(_)) => return Err(format!("{at}.{FIGURES} has {IR_PROVED} but no {IR}")),
        (None, None) => Vec::new(),
    };
    let mut floors = Vec::new();
    for (figure, value) in [(CODE, figures.code), (IR, figures.ir)] {
        let Some(value) = value else {
            continue;
        };
        let points = parse_percent(&value.to_string())
            .map_err(|e| format!("{at}.{FIGURES}.{figure}: {e}"))?;
        let proved = if figure == IR {
            ir_proved.clone()
        } else {
            Vec::new()
        };
        floors.push(Floor {
            kind: kind.to_owned(),
            name: name.to_owned(),
            figure,
            points,
            ir_proved: proved,
        });
    }
    if floors.is_empty() {
        return Err(format!("{at}.{FIGURES} names neither {CODE} nor {IR}"));
    }
    Ok(floors)
}

/// Distinct symbols in sorted order, so the file has one spelling and a diff
/// shows exactly which proof came or went; the program is the node, so no
/// symbol repeats it as `<unit> :: `.
fn proved_list(list: &[String]) -> Option<Vec<String>> {
    let ordered = list.windows(2).all(|pair| matches!(pair, [a, b] if a < b));
    (ordered && list.iter().all(|symbol| !symbol.contains(" :: "))).then(|| list.to_vec())
}

/// Every committed figure measured from `reports`, in the order of `floors`;
/// a figure no report measures is 0 with nothing proved.
///
/// # Errors
/// When a C library's sources cannot be read.
pub fn measure_all(floors: &[Floor], reports: &[Report]) -> Result<Vec<Measured>, String> {
    floors.iter().map(|f| measure(f, reports)).collect()
}

fn measure(floor: &Floor, reports: &[Report]) -> Result<Measured, String> {
    if floor.kind == SCORES {
        return measured_scores(reports)
            .into_iter()
            .find(|m| m.name == floor.name && m.figure == floor.figure)
            .ok_or_else(|| {
                format!(
                    "projects.{SCORES}.{}: no score with that figure; there are {COMPILER} ({CODE}) and {EMITTED_IR} ({IR})",
                    floor.name
                )
            });
    }
    let unit = |of: Kind| {
        reports
            .iter()
            .find(|r| r.kind == of && r.unit == floor.name)
            .cloned()
    };
    let unmeasured = |kind: &str| {
        format!(
            "projects.{}.{}: no {kind} units were measured for it",
            floor.kind, floor.name
        )
    };
    let report = match (floor.kind.as_str(), floor.figure) {
        ("rust", CODE) => unit(Kind::Rust).ok_or_else(|| unmeasured("rust"))?,
        ("c_runtime", CODE) => c_library(&floor.name, reports)?.ok_or_else(|| unmeasured("c"))?,
        ("packages", CODE) => reports
            .iter()
            .find(|r| r.kind == Kind::Osprey && r.unit == format!("{PACKAGES}/{}", floor.name))
            .cloned()
            .ok_or_else(|| unmeasured("osprey"))?,
        (EMITTED_IR, IR) => unit(Kind::Ir).ok_or_else(|| unmeasured("ir"))?,
        _ => Report::new(floor.name.clone(), Kind::Ir, Vec::new()),
    };
    Ok(measured(&floor.kind, &floor.name, floor.figure, &report))
}

fn measured(kind: &str, name: &str, figure: &'static str, report: &Report) -> Measured {
    let mut ir_proved: Vec<String> = if figure == IR {
        report
            .functions
            .iter()
            .filter(|f| f.verified())
            .map(|f| f.name.clone())
            .collect()
    } else {
        Vec::new()
    };
    ir_proved.sort();
    ir_proved.dedup();
    Measured {
        kind: kind.to_owned(),
        name: name.to_owned(),
        figure,
        basis_points: report.basis_points,
        ir_proved,
    }
}

/// The two scores as figures to hold and record.
fn measured_scores(reports: &[Report]) -> Vec<Measured> {
    let scores = scores::scores(reports);
    let figure = |name: &str, figure, score: Score| Measured {
        kind: SCORES.to_owned(),
        name: name.to_owned(),
        figure,
        basis_points: score.basis_points,
        ir_proved: if figure == IR {
            score.proved
        } else {
            Vec::new()
        },
    };
    vec![
        figure(COMPILER, CODE, scores.compiler),
        figure(EMITTED_IR, IR, scores.emitted_ir),
    ]
}

/// The C library `name`: the C report's functions defined in its root source
/// or in any runtime header that source includes, directly or not.
fn c_library(name: &str, reports: &[Report]) -> Result<Option<Report>, String> {
    let Some(runtime) = reports.iter().find(|r| r.kind == Kind::C) else {
        return Ok(None);
    };
    let Some(root) = C_ROOTS
        .iter()
        .map(|ext| format!("{}/{name}.{ext}", runtime.unit))
        .find(|file| Path::new(file).is_file())
    else {
        return Err(format!(
            "projects.c_runtime.{name}: no {name}.c, .m or .h in {}",
            runtime.unit
        ));
    };
    let mut files = vec![root.clone()];
    units::includes(Path::new(""), &root, &mut files)?;
    let functions = runtime
        .functions
        .iter()
        .filter(|f| files.contains(&f.file))
        .cloned()
        .collect();
    Ok(Some(Report::new(name.to_owned(), Kind::C, functions)))
}

/// Every way the measured figures fail their floors, then a line for each
/// figure below [`ENFORCED_POINTS`], which is reported only.
#[must_use]
pub fn verdicts(
    file: &str,
    floors: &[Floor],
    measured: &[Measured],
    reports: &[Report],
) -> (Vec<String>, Vec<String>) {
    let mut failures = unrecorded_ir(floors, reports);
    failures.extend(unrecorded_scores(floors, reports));
    let mut notes = Vec::new();
    for (floor, now) in floors.iter().zip(measured) {
        let at = format!(
            "projects.{}.{}.{FIGURES}.{}",
            floor.kind, floor.name, floor.figure
        );
        if floor.kind == SCORES || floor.points.max(now.basis_points) >= ENFORCED_POINTS {
            failures.extend(held(file, &at, floor, now));
        } else {
            notes.push(format!(
                "{at}: {}% proved (recorded {}%; held exactly from 30%)",
                percent(now.basis_points),
                percent(floor.points)
            ));
        }
    }
    (failures, notes)
}

fn held(file: &str, at: &str, floor: &Floor, now: &Measured) -> Vec<String> {
    let mut failures = Vec::new();
    if now.basis_points < floor.points {
        failures.push(format!("proof coverage ({at}) {}% is below the floor of {}%; it only ratchets up: prove more code, never lower the floor", percent(now.basis_points), percent(floor.points)));
    }
    if now.basis_points > floor.points {
        let shown = percent(now.basis_points);
        failures.push(format!("proof coverage ({at}) rose to {shown}% above the floor of {}%: lock it in by setting {at} to {shown} in {file}", percent(floor.points)));
    }
    for lost in floor
        .ir_proved
        .iter()
        .filter(|p| !now.ir_proved.contains(p))
    {
        failures.push(format!("EMITTED IR PROOF LOST: {} :: {lost} is no longer proved; restore its proof, never drop it from {IR_PROVED}", floor.name));
    }
    for gained in now
        .ir_proved
        .iter()
        .filter(|p| !floor.ir_proved.contains(p))
    {
        failures.push(format!(
            "new emitted IR proof {} :: {gained}: lock it in by adding it to {IR_PROVED} in {file}",
            floor.name
        ));
    }
    failures
}

/// Each score that the file does not record.
fn unrecorded_scores(floors: &[Floor], reports: &[Report]) -> Vec<String> {
    measured_scores(reports)
        .into_iter()
        .filter(|m| {
            !floors
                .iter()
                .any(|f| f.kind == SCORES && f.name == m.name && f.figure == m.figure)
        })
        .map(|m| {
            format!(
                "projects.{SCORES}.{}.{FIGURES}.{} is missing: it is {}%; record it",
                m.name,
                m.figure,
                percent(m.basis_points)
            )
        })
        .collect()
}

/// Each emitted-IR program proved to 30% or more that has no node.
fn unrecorded_ir(floors: &[Floor], reports: &[Report]) -> Vec<String> {
    reports
        .iter()
        .filter(|r| r.kind == Kind::Ir && r.basis_points >= ENFORCED_POINTS)
        .filter(|r| {
            !floors
                .iter()
                .any(|f| f.kind == EMITTED_IR && f.name == r.unit)
        })
        .map(|r| {
            format!(
                "projects.{EMITTED_IR}.\"{}\" is missing: its emitted IR is {}% proved; record it",
                r.unit,
                percent(r.basis_points)
            )
        })
        .collect()
}

/// The figures to record as JSON, `[{kind, name, figure, basis_points,
/// ir_proved}]`: every committed figure measured again, and an `ir` figure for
/// every emitted-IR program and both scores, so a new one gets a node.
/// `scripts/proof/record-proof-floors.py` writes them into the thresholds file.
///
/// # Errors
/// When serialization fails.
pub fn json(measured: &[Measured], reports: &[Report]) -> Result<String, String> {
    let programs = reports
        .iter()
        .filter(|r| r.kind == Kind::Ir)
        .map(measured_ir)
        .chain(measured_scores(reports))
        .filter(|m| {
            !measured
                .iter()
                .any(|known| known.kind == m.kind && known.name == m.name)
        });
    let rows: Vec<Measured> = programs.collect();
    let all: Vec<&Measured> = measured.iter().chain(rows.iter()).collect();
    serde_json::to_string_pretty(&all).map_err(|e| e.to_string())
}

fn measured_ir(report: &Report) -> Measured {
    measured(EMITTED_IR, &report.unit, IR, report)
}
