//! [CI-CODE-RULES] Says which rules of AGENTS.md the code breaks more than its base does.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match osprey_proof_coverage::rules::cli::run(&args) {
        Ok((report, held)) => {
            print!("{report}");
            ExitCode::from(u8::from(!held))
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}
