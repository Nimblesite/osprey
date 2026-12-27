//! [PROOF-COVERAGE-SCORES] The two scores. The compiler score is the proven
//! share of the compiler's own code. The emitted IR score is the share of the
//! IR Osprey emits that is proven for every input: each runtime function and
//! each language feature is one item. They measure different things, so nothing
//! here adds or averages them. Beside them stands what raises neither.

use crate::report::{basis_points, percent, Function, Kind, Report};
use serde::Serialize;

/// One score. What is not proven stays in its total.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Score {
    /// Its name, which stands beside the figure wherever it is printed.
    pub name: &'static str,
    /// What its two counts count.
    pub counts: &'static str,
    /// The proven part.
    pub verified: u64,
    /// All of it.
    pub total: u64,
    /// `verified / total` in hundredths of a percent.
    pub basis_points: u64,
    /// Each proven item by name, sorted.
    pub proved: Vec<String>,
}

/// Both scores and everything that raises neither.
#[derive(Debug, Serialize)]
pub struct Scores {
    /// The compiler's own code.
    pub compiler: Score,
    /// The IR Osprey emits.
    pub emitted_ir: Score,
    /// Proven functions of example programs.
    pub example_functions: usize,
    /// The example programs those functions are in, each memory backend apart.
    pub example_programs: usize,
    /// Runtime functions proven only for inputs somebody picked.
    pub picked_functions: usize,
    /// Osprey package lines generated from proven Lean.
    pub package_lines: u64,
}

/// The scores that `reports` give.
#[must_use]
pub fn scores(reports: &[Report]) -> Scores {
    let of = |kind: Kind| reports.iter().filter(move |r| r.kind == kind);
    let runtime = || {
        of(Kind::C)
            .flat_map(|r| &r.functions)
            .filter(|f| !f.name.starts_with("#define "))
    };
    let features = of(Kind::Feature).flat_map(|r| &r.functions);
    let examples: Vec<usize> = of(Kind::Ir)
        .map(|r| r.functions.iter().filter(|f| f.verified()).count())
        .filter(|proved| *proved > 0)
        .collect();
    Scores {
        compiler: score(
            "COMPILER SCORE",
            "lines of the compiler's own code",
            of(Kind::Rust).flat_map(|r| r.functions.iter().map(|f| (f, f.name.clone(), f.lines))),
        ),
        emitted_ir: score(
            "EMITTED IR SCORE",
            "runtime functions and language features, for every input",
            runtime()
                .map(|f| (f, format!("{} in {}", f.name, f.file), 1))
                .chain(features.map(|f| (f, f.name.clone(), 1))),
        ),
        example_functions: examples.iter().sum(),
        example_programs: examples.len(),
        picked_functions: runtime()
            .filter(|f| !f.verified() && !f.picked.is_empty())
            .count(),
        package_lines: of(Kind::Osprey).map(|r| r.verified_lines).sum(),
    }
}

/// A score over items, each with its name and what it weighs.
fn score<'a>(
    name: &'static str,
    counts: &'static str,
    items: impl Iterator<Item = (&'a Function, String, u64)>,
) -> Score {
    let (mut verified, mut total, mut proved) = (0_u64, 0_u64, Vec::new());
    for (function, item, weight) in items {
        total = total.saturating_add(weight);
        if function.verified() {
            verified = verified.saturating_add(weight);
            proved.push(item);
        }
    }
    proved.sort();
    proved.dedup();
    Score {
        name,
        counts,
        verified,
        total,
        basis_points: basis_points(verified, total),
        proved,
    }
}

/// The scores as the lines under the table.
#[must_use]
pub fn text(scores: &Scores) -> String {
    let line = |s: &Score| {
        format!(
            "{}: {}% ({}/{} {})",
            s.name,
            percent(s.basis_points),
            s.verified,
            s.total,
            s.counts
        )
    };
    format!(
        "{}\n{}\nIn neither score:\n  example programs: {} functions proven in {} programs\n  \
         runtime functions proven only for inputs somebody picked: {}\n  \
         Osprey package lines generated from proven Lean: {}\n",
        line(&scores.compiler),
        line(&scores.emitted_ir),
        scores.example_functions,
        scores.example_programs,
        scores.picked_functions,
        scores.package_lines
    )
}
