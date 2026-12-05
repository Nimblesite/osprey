//! `proof-coverage-sum`: formal-verification coverage totalled across units,
//! failing below `--min` ([PROOF-COVERAGE-SUM]).

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match osprey_proof_coverage::cli::total(&args) {
        Ok((out, held)) => {
            print!("{out}");
            if held {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}
