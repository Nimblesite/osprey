//! [PROOF-COVERAGE] How much of the repository Osprey's proof kernel formally
//! verifies. `proof-coverage` measures one unit (a Rust crate, a C library or
//! an emitted IR module) as a JSON report; `proof-coverage-sum` totals reports
//! across units and fails below a floor, so CI can gate on the percentage.
//!
//! The measure is code lines in function bodies (IR: instructions). A
//! function counts as verified only when a proof gate that CI runs translates
//! its compiled code to Lean and a kernel-checked `theorem` names it; see
//! `docs/specs/tooling/ProofCoverage.md`.

pub mod c_source;
pub mod cli;
pub mod crosscheck;
pub mod gates;
pub mod ir;
pub mod projects;
pub mod report;
pub mod rust_source;
pub mod sum;
pub mod thresholds_model;
pub mod units;
