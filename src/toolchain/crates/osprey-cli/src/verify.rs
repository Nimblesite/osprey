//! `osprey verify` — verification provenance and audit commands
//! ([VERIFY-TCB-AUDIT], `docs/specs/language/0058-ContractsAndVerifiedCode.md`).

use std::process::ExitCode;

const USAGE: &str = "usage: osprey verify audit <trusted.json>";

/// Entry point for `osprey verify`; `args` excludes the `verify` subcommand word.
pub(crate) fn run(args: &[String]) -> ExitCode {
    let [subcommand, file] = args else {
        return crate::usage_error(USAGE);
    };
    if subcommand != "audit" {
        return crate::usage_error(USAGE);
    }
    audit_file(file)
}

fn audit_file(file: &str) -> ExitCode {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{file}: {error}");
            return ExitCode::FAILURE;
        }
    };
    match osprey_project::trusted_ledger::audit_json(&text) {
        Ok(ledger) => {
            outln!("{}", osprey_project::trusted_ledger::summary(&ledger));
            ExitCode::SUCCESS
        }
        Err(errors) => {
            for error in errors {
                eprintln!("{file}: {error}");
            }
            ExitCode::FAILURE
        }
    }
}
