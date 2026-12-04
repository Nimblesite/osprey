//! `proof-coverage`: one unit's formal-verification coverage as JSON
//! ([PROOF-COVERAGE-CLI]).

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match osprey_proof_coverage::cli::measure(&args) {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}
