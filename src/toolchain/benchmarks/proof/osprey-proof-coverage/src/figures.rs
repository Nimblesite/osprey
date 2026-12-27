//! [PROOF-COVERAGE-SCORES] Every project's figures and what they add up to.
//! A figure is one kind of score for one project: how much of it is proven, out
//! of all of it. Two kinds of score exist, and nothing here adds one to the other:
//!
//! - correct by construction: generated from a proven definition;
//! - IR to Lean: a theorem about the IR really emitted, for every input.
//!
//! A project belongs to one total, and each thing measured to one project, so
//! the projects of a total add up to it exactly. What is not proven stays in.

use crate::features;
use crate::generated::{GENERATED_FROM, PACKAGES};
use crate::report::{basis_points, percent, Function, Kind, Report};
use crate::units;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;

/// The score for code generated from a proven definition.
pub const BUILT: &str = "correct_by_construction";
/// The score for code whose emitted IR is proven.
pub const IR: &str = "ir_to_lean";
/// The project kind whose nodes are the totals.
pub const SCORES: &str = "scores";
/// The project kind whose nodes are example programs. They raise no total.
pub const EXAMPLES: &str = "example_programs";
/// The C headers that several libraries include and none of them names.
const SHARED: &str = "shared_headers";

/// One kind of score for one project, or for a total.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Figure {
    /// `projects.<kind>` in the thresholds file.
    pub kind: String,
    /// The project's node name.
    pub name: String,
    /// [`BUILT`] or [`IR`].
    pub score: &'static str,
    /// How much is proven.
    pub proven: u64,
    /// All of it.
    pub total: u64,
    /// `proven / total` in hundredths of a percent.
    pub basis_points: u64,
    /// What both counts count.
    pub of: &'static str,
    /// Each proven function or feature, sorted; empty for a total and for lines.
    pub names: Vec<String>,
}

impl Figure {
    fn over(
        (kind, name): (&str, &str),
        (score, of): (&'static str, &'static str),
        functions: &[&Function],
    ) -> Self {
        let weight = |f: &Function| {
            if matches!(of, LINES | INSTRUCTIONS) {
                f.lines
            } else {
                1
            }
        };
        let mut proven: Vec<&Function> = functions.to_vec();
        proven.retain(|f| {
            f.proofs
                .iter()
                .any(|p| p.starts_with(GENERATED_FROM) == (score == BUILT))
        });
        let mut names: Vec<String> = match score {
            BUILT => Vec::new(),
            _ => proven.iter().map(|f| f.name.clone()).collect(),
        };
        names.sort();
        names.dedup();
        Self {
            names,
            ..Self::counted(
                (kind, name),
                (score, of),
                [&proven, functions].map(|all| all.iter().map(|f| weight(f)).sum()),
            )
        }
    }

    fn counted(
        (kind, name): (&str, &str),
        (score, of): (&'static str, &'static str),
        [proven, total]: [u64; 2],
    ) -> Self {
        Self {
            kind: kind.to_owned(),
            name: name.to_owned(),
            score,
            proven,
            total,
            basis_points: basis_points(proven, total),
            of,
            names: Vec::new(),
        }
    }

    /// `24 of 159040 lines, 0.01%`.
    #[must_use]
    pub fn shown(&self) -> String {
        format!(
            "{} of {} {}, {}%",
            self.proven,
            self.total,
            self.of,
            percent(self.basis_points)
        )
    }
}

const LINES: &str = "lines";
const FUNCTIONS: &str = "functions";
const INSTRUCTIONS: &str = "instructions";
const FEATURES: &str = "features";

/// The total a project of this kind belongs to; an example program has none.
fn total_of(kind: &str) -> Option<&str> {
    match kind {
        EXAMPLES => None,
        "rust" => Some("compiler"),
        "ferroui" => Some("packages"),
        other => Some(other),
    }
}

/// Every project's figures. `nodes` are the C libraries that have a node, so a
/// library that is one header is known as one.
///
/// # Errors
/// When a C library's sources cannot be read.
pub fn projects(reports: &[Report], nodes: &[String]) -> Result<Vec<Figure>, String> {
    let mut found = Vec::new();
    for report in reports {
        let all: Vec<&Function> = report.functions.iter().collect();
        let unit = report.unit.as_str();
        match report.kind {
            Kind::Rust => found.push(Figure::over(("rust", unit), (BUILT, LINES), &all)),
            Kind::Editor => found.push(Figure::over(("editor", unit), (BUILT, LINES), &all)),
            Kind::Ir => found.push(Figure::over((EXAMPLES, unit), (IR, INSTRUCTIONS), &all)),
            Kind::Osprey => {
                let name = unit.strip_prefix(&format!("{PACKAGES}/")).unwrap_or(unit);
                let kind = if name == "ferroui" { name } else { "packages" };
                found.push(Figure::over((kind, name), (BUILT, LINES), &all));
            }
            Kind::Feature => found.extend(features::GROUPS.map(|(name, from)| {
                let group: Vec<&Function> =
                    all.iter().filter(|f| f.file == from).copied().collect();
                Figure::over(("language_features", name), (IR, FEATURES), &group)
            })),
            Kind::C => found.extend(c_libraries(report, nodes)?),
        }
    }
    Ok(found)
}

/// Both figures of every C library. A header belongs to the library of its own
/// name, or else to the only library that includes it, or else to [`SHARED`].
fn c_libraries(report: &Report, nodes: &[String]) -> Result<Vec<Figure>, String> {
    let libraries = units::c_libraries(Path::new(&report.unit))?;
    let owner = |file: &str| {
        let stem = Path::new(file)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        if nodes.iter().any(|n| *n == stem) || libraries.iter().any(|(name, _)| *name == stem) {
            return stem.into_owned();
        }
        let mut including = libraries
            .iter()
            .filter(|(_, files)| files.iter().any(|f| f == file));
        match (including.next(), including.next()) {
            (Some((name, _)), None) => name.clone(),
            _ => SHARED.to_owned(),
        }
    };
    let placed: Vec<(String, &Function)> = report
        .functions
        .iter()
        .filter(|f| !f.name.starts_with("#define "))
        .map(|f| (owner(&f.file), f))
        .collect();
    let mut names: Vec<&String> = placed.iter().map(|(name, _)| name).collect();
    names.extend(nodes);
    names.sort();
    names.dedup();
    Ok(names
        .into_iter()
        .flat_map(|name| {
            let its: Vec<&Function> = placed
                .iter()
                .filter(|(o, _)| o == name)
                .map(|(_, f)| *f)
                .collect();
            [BUILT, IR].map(|score| Figure::over(("c_runtime", name), (score, FUNCTIONS), &its))
        })
        .collect())
}

/// What the projects add up to: one total for each kind of score of the
/// compiler, the C runtime, the language features, the packages and the editor.
#[must_use]
pub fn totals(projects: &[Figure]) -> Vec<Figure> {
    let mut sums: Vec<Figure> = Vec::new();
    for figure in projects {
        let Some(name) = total_of(&figure.kind) else {
            continue;
        };
        let same = sums
            .iter_mut()
            .find(|t| t.name == name && t.score == figure.score);
        let so_far = same.as_ref().map_or([0, 0], |t| [t.proven, t.total]);
        let counts = [
            so_far[0].saturating_add(figure.proven),
            so_far[1].saturating_add(figure.total),
        ];
        let sum = Figure::counted((SCORES, name), (figure.score, figure.of), counts);
        match same {
            Some(slot) => *slot = sum,
            None => sums.push(sum),
        }
    }
    sums
}

/// What stays unproven of code that is generated from a proven definition.
const LIMITS: &str = "What `correct by construction` does not cover: the generator that writes the code from the proven definition, and whether the handwritten code that calls it passes the right values.";

/// The totals, then what raises none of them, as the lines under the table.
#[must_use]
pub fn text(projects: &[Figure], reports: &[Report]) -> String {
    let lines = totals(projects).into_iter().map(|t| {
        let score = if t.score == BUILT {
            "correct by construction"
        } else {
            "IR to Lean, for every input"
        };
        format!(
            "{}, {score}: {}",
            t.name.replace('_', " ").to_uppercase(),
            t.shown()
        )
    });
    let examples: Vec<usize> = projects
        .iter()
        .filter(|f| f.kind == EXAMPLES && f.proven > 0)
        .map(|f| f.names.len())
        .collect();
    let picked = reports
        .iter()
        .filter(|r| r.kind == Kind::C)
        .flat_map(|r| &r.functions)
        .filter(|f| !f.verified() && !f.picked.is_empty())
        .count();
    let refused = reports
        .iter()
        .flat_map(|r| &r.functions)
        .filter(|f| !f.refused.is_empty())
        .count();
    let some_forms = reports
        .iter()
        .flat_map(|r| &r.functions)
        .filter(|f| !f.verified() && !f.forms.is_empty())
        .count();
    let builds = generated_lines(reports)
        .into_iter()
        .chain(release_lines(reports));
    let apart = [
        LIMITS.to_owned(),
        "In no score:".to_owned(),
        format!(
            "  example programs: {} functions proven in {} programs",
            examples.iter().sum::<usize>(),
            examples.len()
        ),
        format!("  runtime functions proven only for inputs somebody picked: {picked}"),
        format!("  language features proven only in some of their forms: {some_forms}"),
        format!("  generated code that passes every check of the tool and still waits for two signatures: {}", unsigned(reports)),
        format!("  proofs refused, because this run could not show what they say about the code: {refused}"),
    ];
    let listed = |shown: fn(&Function) -> Option<String>| -> BTreeSet<String> {
        let all = reports.iter().flat_map(|r| &r.functions);
        all.filter_map(shown).collect()
    };
    let says = listed(|f| {
        (f.verified() && !f.says.is_empty()).then(|| format!("  {}: {}", f.name, f.says.join("; ")))
    });
    let because = listed(|f| {
        (!f.because.is_empty()).then(|| format!("    {}: {}", f.name, f.because.join("; ")))
    });
    let title = (!says.is_empty()).then(|| "What is proven, and no more:".to_owned());
    lines
        .chain(builds)
        .chain(title)
        .chain(says)
        .chain(apart)
        .chain(because)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// How much of the code that ships is generated from Lean, proven or not, beside
/// how much of it is proven too, then what each generated function lacks. The
/// first is no score, and nothing adds it to one.
fn generated_lines(reports: &[Report]) -> Vec<String> {
    let kinds = [
        (Kind::Rust, "COMPILER", LINES),
        (Kind::C, "C RUNTIME", FUNCTIONS),
        (Kind::Osprey, "PACKAGES", LINES),
    ];
    let mut shown = vec!["Generated from Lean and called by shipped code, proven or not (no score) | generated and proven (the score):".to_owned()];
    let mut lacking = Vec::new();
    for (kind, name, of) in kinds {
        let its = reports.iter().filter(|r| r.kind == kind);
        let all: Vec<&Function> = its
            .flat_map(|r| &r.functions)
            .filter(|f| !f.name.starts_with("#define "))
            .collect();
        let weight = |f: &Function| if of == LINES { f.lines } else { 1 };
        let total = all.iter().map(|f| weight(f)).sum();
        let part = |holds: &dyn Fn(&Function) -> bool| {
            let sum = all.iter().filter(|f| holds(f)).map(|f| weight(f)).sum();
            Figure::counted(("", name), (BUILT, of), [sum, total]).shown()
        };
        let proven = |f: &Function| f.proofs.iter().any(|p| p.starts_with(GENERATED_FROM));
        shown.push(format!(
            "  {name}: GENERATED FROM LEAN {} | GENERATED AND PROVEN {}",
            part(&|f| f.runs),
            part(&proven)
        ));
        let rest = all.iter().filter(|f| f.runs && !proven(f));
        lacking.extend(rest.map(|f| format!("  {name} {}: {}", f.name, f.lacks)));
    }
    lacking.sort();
    shown.push("Generated and not proven:".to_owned());
    shown.extend(lacking);
    shown
}

/// How much code only lacks signatures, for each kind of project that has some.
fn unsigned(reports: &[Report]) -> String {
    let kinds = [
        (Kind::Rust, "compiler"),
        (Kind::C, "C runtime"),
        (Kind::Osprey, "packages"),
    ];
    let shown = kinds.into_iter().filter_map(|(kind, name)| {
        let its = reports.iter().filter(|r| r.kind == kind);
        let waiting: Vec<&Function> = its
            .flat_map(|r| &r.functions)
            .filter(|f| !f.unsigned.is_empty())
            .collect();
        let lines: u64 = waiting.iter().map(|f| f.lines).sum();
        (!waiting.is_empty()).then(|| format!("{name}: {} functions, {lines} lines", waiting.len()))
    });
    let all = shown.collect::<Vec<_>>().join("; ");
    if all.is_empty() {
        "none".to_owned()
    } else {
        all
    }
}

/// How many runtime functions are proven as each release target ships them, and
/// how many would be if every target used the compiler that the proofs are about.
fn release_lines(reports: &[Report]) -> Vec<String> {
    let runtime = || {
        reports
            .iter()
            .filter(|r| r.kind == Kind::C)
            .flat_map(|r| &r.functions)
    };
    let mut shown: Vec<String> = reports
        .iter()
        .flat_map(|r| &r.release_targets)
        .map(|target| {
            let on_it = runtime().filter(|f| f.targets.contains(target)).count();
            format!("  on {target}: {on_it}")
        })
        .collect();
    if !shown.is_empty() {
        let same = runtime().filter(|f| f.same_ir).count();
        shown.push(format!(
            "  if every target were built with the proven compiler: {same}"
        ));
        shown.insert(0, "C runtime functions proven as they ship:".to_owned());
    }
    shown
}
