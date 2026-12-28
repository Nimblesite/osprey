//! [PROOF-COVERAGE-REPORT] One unit's coverage: every function it defines, its
//! size in lines, and the proof gates whose kernel-checked theorems cover it.

use serde::{Deserialize, Serialize};

/// What a unit is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A Cargo package: Rust source lines in function bodies.
    Rust,
    /// A C library directory: C source lines in function bodies.
    C,
    /// An emitted LLVM IR module: instructions in function bodies.
    Ir,
    /// An Osprey package: its source lines, and the definitions among them that
    /// are generated from proven Lean.
    Osprey,
    /// The language's features [PROOF-COVERAGE-FEATURES]: one line for each.
    Feature,
    /// The editor extension: its source lines.
    Editor,
}

/// One function definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Function {
    /// The symbol as it is defined.
    pub name: String,
    /// The file that defines it, relative to the repository root.
    pub file: String,
    /// Code lines in its body (IR: instructions).
    pub lines: u64,
    /// The proof gates (`scripts/proof/<gate>.sh`) whose theorems cover it, or
    /// the proven Lean it is generated from. In a C library and for a language
    /// feature only a gate that proves it for every input is here.
    pub proofs: Vec<String>,
    /// The gates that prove it only for inputs somebody picked. They raise no
    /// score [PROOF-COVERAGE-ANY-INPUT].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picked: Vec<String>,
    /// The proofs that count for nothing, because this run could not show what
    /// they say about the code.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refused: Vec<String>,
    /// Why they were refused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub because: Vec<String>,
    /// The Lean files that hold the proof and what it is about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proven_in: Vec<String>,
    /// What the theorems say that breaking it made false. The proof that counts
    /// says this and no more [PROOF-COVERAGE-BROKEN].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub says: Vec<String>,
    /// The gates whose proof is not about what every release target ships. They
    /// raise no score [PROOF-COVERAGE-RELEASE].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_build: Vec<String>,
    /// Whether the release build's commands give the IR that a gate proved.
    #[serde(default)]
    pub same_ir: bool,
    /// The release targets that ship what a gate proved.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<String>,
    /// The proofs that pass every check of the tool and that two agents have not
    /// signed. They raise no score [PROOF-GUARD-SIGNED].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsigned: Vec<String>,
    /// For code generated from Lean: whether shipped code calls it.
    #[serde(default)]
    pub runs: bool,
    /// For code generated from Lean that is not proven: what it lacks.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lacks: String,
    /// The forms of a language feature that are proven
    /// [PROOF-COVERAGE-FEATURES].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forms: Vec<String>,
}

impl Function {
    /// A function that `proofs` cover, with nothing proved for picked inputs.
    #[must_use]
    pub fn new(name: String, file: &str, lines: u64, proofs: Vec<String>) -> Self {
        Self {
            name,
            file: file.to_owned(),
            lines,
            proofs,
            picked: Vec::new(),
            refused: Vec::new(),
            because: Vec::new(),
            proven_in: Vec::new(),
            says: Vec::new(),
            other_build: Vec::new(),
            same_ir: false,
            targets: Vec::new(),
            unsigned: Vec::new(),
            runs: false,
            lacks: String::new(),
            forms: Vec::new(),
        }
    }

    /// Puts every proof of it out of the count, for this reason.
    pub fn refuse(&mut self, reason: String) {
        if !self.proofs.is_empty() || !self.refused.is_empty() {
            self.refused.append(&mut self.proofs);
            self.because.push(reason);
        }
    }

    /// Whether `gate` proves anything about this function.
    #[must_use]
    pub fn proved_by(&self, gate: &str) -> bool {
        self.proofs
            .iter()
            .chain(&self.picked)
            .chain(&self.refused)
            .chain(&self.other_build)
            .any(|g| g == gate)
    }

    /// Whether a proof gate covers this function.
    #[must_use]
    pub const fn verified(&self) -> bool {
        !self.proofs.is_empty()
    }
}

/// One measured unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// The unit's name: a crate, a library path or `program (memory)`.
    pub unit: String,
    /// What it was measured from.
    pub kind: Kind,
    /// Code lines in every function body.
    pub total_lines: u64,
    /// Code lines in verified function bodies.
    pub verified_lines: u64,
    /// `verified_lines / total_lines` in hundredths of a percent.
    pub basis_points: u64,
    /// Every function, in source order.
    pub functions: Vec<Function>,
    /// For the C runtime, every target it is released for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub release_targets: Vec<String>,
    /// The run it was measured in [PROOF-COVERAGE-ONE-RUN].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub run: String,
}

impl Report {
    /// A report whose totals are derived from `functions`.
    #[must_use]
    pub fn new(unit: String, kind: Kind, functions: Vec<Function>) -> Self {
        let total_lines = functions.iter().map(|f| f.lines).sum();
        let verified_lines = functions
            .iter()
            .filter(|f| f.verified())
            .map(|f| f.lines)
            .sum();
        Self {
            unit,
            kind,
            total_lines,
            verified_lines,
            basis_points: basis_points(verified_lines, total_lines),
            functions,
            release_targets: Vec::new(),
            run: String::new(),
        }
    }

    /// The same report with its totals derived again from its functions, so a
    /// report edited by hand cannot claim more than its functions show.
    #[must_use]
    pub fn recomputed(self) -> Self {
        Self {
            release_targets: self.release_targets,
            run: self.run,
            ..Self::new(self.unit, self.kind, self.functions)
        }
    }
}

/// `part / whole` in hundredths of a percent, rounded down; an empty whole is 0.
#[must_use]
pub fn basis_points(part: u64, whole: u64) -> u64 {
    let scaled = u128::from(part).saturating_mul(10_000);
    u64::try_from(scaled.checked_div(u128::from(whole)).unwrap_or(0)).unwrap_or(u64::MAX)
}

/// Basis points as a percentage with two decimals: `1234` is `12.34`.
#[must_use]
pub fn percent(basis_points: u64) -> String {
    format!("{}.{:02}", basis_points / 100, basis_points % 100)
}

/// A percentage such as `12`, `12.3` or `12.34` as basis points.
///
/// # Errors
/// When the text is not a percentage from 0 to 100 with at most two decimals.
pub fn parse_percent(text: &str) -> Result<u64, String> {
    let (whole, fraction) = text
        .split_once('.')
        .map_or((text, None), |(w, f)| (w, Some(f)));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let fraction_ok = fraction.is_none_or(|f| f.len() <= 2 && digits(f));
    let fraction = fraction.unwrap_or_default();
    let invalid = || format!("not a percentage with at most two decimals: {text}");
    if !digits(whole) || !fraction_ok {
        return Err(invalid());
    }
    let number = |s: &str| s.parse::<u64>().map_err(|e| format!("{}: {e}", invalid()));
    let cents = number(&format!("{fraction:0<2}"))?;
    let points = number(whole)?.saturating_mul(100).saturating_add(cents);
    if points > 10_000 {
        Err(invalid())
    } else {
        Ok(points)
    }
}

/// Code lines among `lines`: not blank and not only a `//` comment.
pub fn code_lines<'a>(lines: impl Iterator<Item = &'a str>) -> u64 {
    let counted = lines.filter(|line| {
        let trimmed = line.trim();
        !trimmed.is_empty() && !trimmed.starts_with("//")
    });
    u64::try_from(counted.count()).unwrap_or(u64::MAX)
}
