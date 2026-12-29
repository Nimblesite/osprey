//! [PROOF-COVERAGE] How much of the repository Osprey's proof kernel formally
//! verifies. `proof-coverage` measures one unit (a Rust crate, a C library or
//! an emitted IR module) as a JSON report; `proof-coverage-sum` works out two
//! scores from the reports, which are never added or averaged, and holds each
//! one at its recorded figure.
//!
//! The compiler score is about the compiler's own code. The emitted IR score is
//! about the IR Osprey emits, proven for every input. A theorem about a model
//! counts for nothing, and one about an example program or about inputs somebody
//! picked raises neither score; see `docs/specs/tooling/ProofCoverage.md`.

pub mod answers;
pub mod any_input;
pub mod assumptions;
pub mod banner;
pub mod break_ir;
pub mod breaks;
pub mod c_source;
pub mod called;
pub mod cli;
pub mod compiled;
pub mod crosscheck;
pub mod evidence;
pub mod features;
pub mod figures;
pub mod fitted;
pub mod gates;
pub mod generated;
pub mod history;
pub mod ir;
pub mod ir_text;
pub mod kinds;
pub mod manifest;
pub mod named_check;
pub mod projects;
pub mod refusals;
pub mod release;
pub mod report;
pub mod rules;
pub mod rust_source;
pub mod signature_check;
pub mod signatures;
pub mod steps;
pub mod sum;
pub mod table;
pub mod thresholds_model;
pub mod units;
pub mod vacuous;
