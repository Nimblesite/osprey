//! No file of a project with an error is checked, built or run.
//! Implements [COMPILER-RED-FILE] (docs/specs/tooling/ErrorMessages.md).

use crate::invocation::Cli;
use crate::pipeline::{gate, passes, print_project_errors};
use crate::project::CompilationInput;
use std::process::ExitCode;

/// Refuse the file `cli` names when the project it sits in has an error, printing that error.
/// Warnings stop nothing: the file's own run reports what it was asked to.
pub(crate) fn refuse(cli: &Cli) -> Result<(), ExitCode> {
    let project = match CompilationInput::enclosing_project(&cli.path) {
        None => return Ok(()),
        Some(Ok(project)) => project,
        Some(Err(errors)) => {
            print_project_errors(&errors, &cli.path);
            return Err(ExitCode::FAILURE);
        }
    };
    let check = Cli::errors_only(cli);
    if passes(&check, &project) {
        return Ok(());
    }
    gate(&check, &project).map(drop)
}
