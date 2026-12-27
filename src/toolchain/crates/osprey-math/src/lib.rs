//! Math to code ([MATH-CODE], `docs/specs/tooling/MathToCode.md`).
//!
//! Mathematics is written as Lean 4 definitions; `osprey-lean` reads a
//! fragment of Lean, and this crate writes the Osprey module that computes the
//! same values, with the fewest annotations Osprey's own checker needs. It
//! refuses, by name, everything it cannot translate exactly.

mod settle;

pub use osprey_lean::{generate_rust, Code, Refusal, EXTENSION};

/// Generate the Osprey module for one Lean math source. The file's name is
/// quoted in the header and names the module of a source with no `namespace`.
///
/// # Errors
/// The first refusal of [MATH-CODE-REFUSALS]; nothing is generated.
pub fn generate(file: impl AsRef<std::path::Path>, source: &str) -> Result<String, Refusal> {
    let lean = osprey_lean::Lean::read(file, source)?;
    let written = settle::settled(&lean)?;
    lean.osprey(&written)
}
