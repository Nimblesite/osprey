//! Diagnostics for a file that belongs to a project: assembly, sibling and
//! manifest failures reported on the open file.
use super::diagnostic;
use super::warning;
use crate::project_cache::Prove;
use crate::project_sources::Sources;
use crate::warning_actions::Analysis;
use crate::workspace::file_path;
use crate::workspace::same_path;
use lspkit::vfs::PositionEncoding;
use lspkit_server::Diagnostic;
use lspkit_server::Severity;
use osprey_ast::Position;
use osprey_project::AssembledProject;
use osprey_project::ProjectError;
use std::path::Path;

pub(super) fn project_diagnostics(
    source: &str,
    uri: &str,
    encoding: PositionEncoding,
    snapshot: Option<Result<Sources, Vec<ProjectError>>>,
    cache: &crate::project_cache::ProjectCache,
    prove: Prove<'_>,
) -> Option<Analysis> {
    let file = file_path(uri)?;
    let snapshot = match snapshot? {
        Ok(snapshot) if snapshot.errors.is_empty() => snapshot,
        Ok(Sources { errors, .. }) | Err(errors) => {
            return Some(load_failure(source, &file, &errors, encoding))
        }
    };
    let mut files = snapshot.files.iter();
    if !files.any(|candidate| same_path(&candidate.path, &file)) {
        return None;
    }
    // Nothing is reported from a proof over sources the editor could not read.
    let incomplete = snapshot.incomplete;
    let prove = if incomplete { Prove::No } else { prove };
    let shared = cache.checked(&snapshot.root, &snapshot.config, &snapshot.files);
    let mut analysis = checked_file(source, &file, &shared, encoding, prove);
    if incomplete {
        // Disk fallback proves errors, but cannot justify edits to live code.
        analysis.fixes.clear();
        let found = &mut analysis.diagnostics;
        found.retain(|diagnostic| diagnostic.severity == Severity::Error);
    }
    Some(analysis)
}

/// What the check of its whole project says of `file`.
fn checked_file(
    source: &str,
    file: &Path,
    shared: &crate::project_cache::Checked,
    encoding: PositionEncoding,
    prove: Prove<'_>,
) -> Analysis {
    match &shared.assembled {
        Ok(project) => {
            let warnings = shared.warnings_in(project, file, prove);
            assembled_type_errors(source, file, project, &shared.errors, &warnings, encoding)
        }
        Err(errors) => project_errors(source, file, errors, encoding).into(),
    }
}

pub(super) fn assembled_type_errors(
    source: &str,
    file: &Path,
    project: &AssembledProject,
    errors: &[osprey_types::TypeError],
    warnings: &crate::warning_actions::Warnings,
    encoding: PositionEncoding,
) -> Analysis {
    let diagnostics: Vec<_> = errors
        .iter()
        .filter_map(|error| {
            let position = if let Some(global) = error.position {
                let (owner, line) = project.source_at_line(global.line)?;
                same_path(&owner.path, file).then_some(Position {
                    line,
                    column: global.column,
                })?
            } else {
                let is_entry = project
                    .entry()
                    .is_some_and(|entry| same_path(&entry.path, file));
                is_entry.then_some(Position { line: 1, column: 0 })?
            };
            Some(diagnostic(
                source,
                position,
                &error.message,
                "type-error",
                encoding,
            ))
        })
        .collect();
    let mut analysis = Analysis::from(diagnostics);
    if errors.is_empty() {
        // [LSP-MODULE-ADVICE]: retain the compiler's rule and physical owner.
        analysis
            .diagnostics
            .extend(project.warnings.iter().filter_map(|advice| {
                let (owner, line) = project.source_at_line(advice.position.line)?;
                same_path(&owner.path, file).then(|| {
                    warning(
                        source,
                        Position {
                            line,
                            column: advice.position.column,
                        },
                        &advice.message,
                        advice.rule,
                        encoding,
                    )
                })
            }));
        if let Some(metadata) = project
            .sources
            .iter()
            .find(|owner| same_path(&owner.path, file))
        {
            analysis.add_project_warnings(source, warnings, metadata.flavor, encoding, &|global| {
                let (owner, line) = project.source_at_line(global.line)?;
                same_path(&owner.path, file).then_some(Position {
                    line,
                    column: global.column,
                })
            });
        }
    }
    analysis
}

/// The errors of the manifest at `uri`, on their own lines: what the project
/// cannot be read for, never a fault in one of its sources. Implements
/// [LSP-DIAGNOSTICS-MANIFEST-ERRORS].
pub(crate) fn manifest_errors(
    text: &str,
    uri: &str,
    encoding: PositionEncoding,
) -> Vec<Diagnostic> {
    let Some(file) = file_path(uri) else {
        return Vec::new();
    };
    let root = file.parent().unwrap_or(&file);
    let errors = osprey_project::discover_manifest(root, Some(text))
        .err()
        .unwrap_or_default();
    project_errors(text, &file, &errors, encoding)
}

/// A project that failed to load: this file's share of the errors, and the
/// other sources that own the rest.
fn load_failure(
    source: &str,
    file: &Path,
    errors: &[ProjectError],
    encoding: PositionEncoding,
) -> Analysis {
    let mut analysis: Analysis = project_load_errors(source, file, errors, encoding).into();
    analysis.owners = errors
        .iter()
        .filter_map(|error| error.path.clone())
        .filter(|owner| !same_path(owner, file) && owner.is_file())
        .collect();
    analysis.owners.dedup();
    analysis
}

/// Loading failures in closed siblings or the manifest must not clear the
/// open file's diagnostics and make an unanalyzable project appear healthy.
/// A failure in another source is that source's to report: the server
/// publishes every owner [`load_failure`] names, so this file stays quiet
/// (#475). A manifest failure is one notice here, never a copy per error
/// [LSP-DIAGNOSTICS].
pub(super) fn project_load_errors(
    source: &str,
    file: &Path,
    errors: &[ProjectError],
    encoding: PositionEncoding,
) -> Vec<Diagnostic> {
    let (own, foreign): (Vec<_>, Vec<_>) = errors
        .iter()
        .filter(|error| !reported_by_sibling(file, error))
        .cloned()
        .partition(|error| {
            error
                .path
                .as_ref()
                .is_none_or(|owner| same_path(owner, file))
        });
    let mut diagnostics = project_errors(source, file, &own, encoding);
    diagnostics.extend(foreign.first().map(|first| {
        let message = foreign_notice(file, first, foreign.len());
        diagnostic(
            source,
            Position { line: 1, column: 0 },
            &message,
            "project-error",
            encoding,
        )
    }));
    diagnostics
}

/// Whether `error` belongs to another source file, which reports it on its own lines.
fn reported_by_sibling(file: &Path, error: &ProjectError) -> bool {
    error.path.as_deref().is_some_and(|owner| {
        !same_path(owner, file)
            && owner.file_name() != Some(std::ffi::OsStr::new("osprey.toml"))
            && owner.is_file()
    })
}

/// One notice for the errors this file's project has elsewhere: the first, by its path within
/// the repository, and how many.
fn foreign_notice(file: &Path, first: &ProjectError, count: usize) -> String {
    let root = crate::workspace::repository(file).unwrap_or_default();
    let owner = first.path.as_ref().map_or_else(String::new, |path| {
        path.strip_prefix(&root)
            .unwrap_or(path)
            .display()
            .to_string()
    });
    let line = first
        .line
        .map_or_else(String::new, |line| format!(":{line}"));
    let more = if count > 1 {
        format!(" ({count} errors)")
    } else {
        String::new()
    };
    format!(
        "This project cannot be analyzed until {owner}{line} is fixed{more}: {}. Fix it there.",
        first.message.trim_end_matches('.')
    )
}

pub(super) fn project_errors(
    source: &str,
    file: &Path,
    errors: &[ProjectError],
    encoding: PositionEncoding,
) -> Vec<Diagnostic> {
    errors
        .iter()
        .filter(|error| {
            error
                .path
                .as_deref()
                .is_none_or(|path| same_path(path, file))
        })
        .map(|error| {
            let position = Position {
                line: error
                    .line
                    .and_then(|line| u32::try_from(line).ok())
                    .unwrap_or(1),
                column: error
                    .column
                    .and_then(|column| u32::try_from(column).ok())
                    .unwrap_or(0),
            };
            diagnostic(source, position, &error.message, "project-error", encoding)
        })
        .collect()
}
