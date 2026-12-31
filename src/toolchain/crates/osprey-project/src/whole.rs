//! A directory project loaded and assembled in one operation.

use crate::dart_packages::Purpose;
use crate::{assemble, discover, erase_disciplines, load, parse_sources};
use crate::{AssembledProject, ProjectError};
use std::path::Path;

/// Load and assemble a directory project in one operation.
///
/// # Errors
///
/// Returns all loading, parsing, and project-assembly diagnostics.
pub fn load_and_assemble(root: &Path) -> Result<AssembledProject, Vec<ProjectError>> {
    let (config, sources) = load(root)?;
    assemble(&config, &sources)
}

/// [`load_and_assemble`] for the names and places of a project's tests alone
/// ([TESTING-LIST]). The program is fit for no build: a Dart rule that takes an
/// analysis of the whole project is not checked (#1034).
///
/// # Errors
///
/// Returns all loading, parsing, and project-assembly diagnostics.
pub fn load_test_list(root: &Path) -> Result<AssembledProject, Vec<ProjectError>> {
    let (config, paths) = discover(root)?;
    let sources = parse_sources(paths, &config, Purpose::TestList)?;
    assemble(&config, &erase_disciplines(&config, sources)?)
}
