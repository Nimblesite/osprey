//! In-process diagnostics.
//!
//! The compiler front-end is called directly: [`osprey_syntax::parse_program`] for
//! syntax errors and [`osprey_types::check_program`] for type errors, mapped to
//! the [`lspkit_server::Diagnostic`] the diagnostics bus fans out.
//! Implements [LSP-DIAGNOSTICS].

use lspkit::vfs::PositionEncoding;
use lspkit_server::{Diagnostic, Severity};
use osprey_ast::{Position, Program};
use osprey_project::{AssembledProject, ProjectError};
use std::path::{Path, PathBuf};

// URI/path resolution and project discovery live once, in `workspace`: the
// editor's idea of which files form a program must be the compiler's.
use crate::workspace::file_path;

use crate::project_cache::Prove;
use crate::warning_actions::{Analysis, Warnings};

const SOURCE: &str = "osprey";

/// Compute diagnostics for `source`. The document `path` selects the flavor
/// (`.ospml` ⇒ ML), so a layout-flavor file is parsed by its own frontend
/// instead of misreported as broken Default syntax. Syntax errors are reported
/// alone (an unparsable file is not type-checked, matching the CLI gate); a clean
/// parse is then type-checked.
#[cfg(test)]
#[must_use]
pub(crate) fn compute(source: &str, path: &str, encoding: PositionEncoding) -> Vec<Diagnostic> {
    analyze(source, path, encoding).diagnostics
}

#[cfg(test)]
pub(crate) fn analyze(source: &str, path: &str, encoding: PositionEncoding) -> Analysis {
    analyze_live(source, path, encoding, None)
}

#[cfg(test)]
pub(crate) fn analyze_live(
    source: &str,
    path: &str,
    encoding: PositionEncoding,
    vfs: Option<&lspkit::vfs::Vfs>,
) -> Analysis {
    analyze_cached(
        source,
        path,
        encoding,
        vfs,
        &crate::project_cache::ProjectCache::default(),
        Prove::Until(&|| false),
    )
}

pub(crate) fn analyze_cached(
    source: &str,
    path: &str,
    encoding: PositionEncoding,
    vfs: Option<&lspkit::vfs::Vfs>,
    cache: &crate::project_cache::ProjectCache,
    prove: Prove<'_>,
) -> Analysis {
    let file = file_path(path).unwrap_or_else(|| PathBuf::from(path));
    if let Some(analysis) = math_diagnostics(source, &file, encoding) {
        return analysis;
    }
    let config = osprey_project::ProjectConfig::nearest(&file).ok().flatten();
    let strategy = memory_of(config.as_ref());
    let mut analysis = analyze_every_rule(source, path, encoding, vfs, cache, prove, strategy);
    leveled(
        &mut analysis.diagnostics,
        &config.map_or_default(|config| config.lints),
    );
    analysis
}

fn memory_of(config: Option<&osprey_project::ProjectConfig>) -> &str {
    config
        .and_then(|config| config.memory.as_deref())
        .unwrap_or("gc")
}

/// Every finding at the severity of the project's lint levels, the compiler's
/// own ([LINT-LEVELS]): an allowed rule is dropped and a denied one is an
/// error. Errors stay errors; only a registered lint is re-levelled, so a
/// skipped test stays loud.
fn leveled(diagnostics: &mut Vec<Diagnostic>, levels: &osprey_types::LintLevels) {
    use osprey_types::LintLevel;
    diagnostics.retain_mut(|diagnostic| {
        let Some(code) = diagnostic.code.as_deref() else {
            return true;
        };
        if diagnostic.severity == Severity::Error || !osprey_types::LintLevels::recognizes(code) {
            return true;
        }
        diagnostic.severity = match levels.level(code) {
            LintLevel::Allow => return false,
            LintLevel::Info => Severity::Information,
            LintLevel::Warn => diagnostic.severity,
            LintLevel::Deny => Severity::Error,
        };
        true
    });
}

fn analyze_every_rule(
    source: &str,
    path: &str,
    encoding: PositionEncoding,
    vfs: Option<&lspkit::vfs::Vfs>,
    cache: &crate::project_cache::ProjectCache,
    prove: Prove<'_>,
    strategy: &str,
) -> Analysis {
    let snapshot = cache.sources(path, vfs, Some(source));
    if snapshot.is_none() && crate::workspace::stock_dart(Path::new(path), source) {
        return Vec::new().into();
    }
    let view = snapshot
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .map_or_else(crate::workspace::View::default, |sources| {
            sources.view(path)
        });
    // [FLAVOR-SELECT] makes a marker/extension disagreement a hard error, and
    // the CLI refuses to build such a file. Resolve FIRST and report the
    // conflict as the document's only finding: guessing a flavor would parse
    // the file with the wrong frontend and bury the real fault under a cascade
    // of phantom syntax and type errors.
    let flavor = match osprey_syntax::resolve_flavor(view.configured, path, source) {
        Ok(flavor) => flavor,
        Err(message) => {
            return vec![diagnostic(
                source,
                marker_position(source),
                &message,
                "flavor-error",
                encoding,
            )]
            .into();
        }
    };
    if snapshot.is_none()
        && let Some(analysis) = unchecked_discipline(source, path, encoding)
    {
        return analysis;
    }
    let parsed = view.parsed(path, source);
    if !parsed.errors.is_empty() {
        return parsed
            .errors
            .iter()
            .map(|e| diagnostic(source, e.position, &e.message, "syntax-error", encoding))
            .collect::<Vec<_>>()
            .into();
    }
    let mut analysis = project_diagnostics(source, path, encoding, snapshot, cache, prove)
        .or_else(|| unchecked_discipline(source, path, encoding))
        .or_else(|| standalone_diagnostics(source, path, flavor, &parsed.program, encoding, prove))
        .unwrap_or_else(|| type_diagnostics(source, &parsed.program, flavor, encoding, prove));
    // Like every other warning, documentation advice waits for a file that
    // checks: an error is the only finding worth reading until it is fixed.
    if analysis
        .diagnostics
        .iter()
        .all(|d| d.severity != Severity::Error)
    {
        analysis
            .diagnostics
            .extend(crate::undocumented::diagnostics(
                source,
                &parsed.program,
                flavor,
                Path::new(path),
                encoding,
                strategy,
            ));
    }
    analysis
        .diagnostics
        .extend(unread_contracts(source, path, flavor, encoding));
    analysis
        .diagnostics
        .extend(skip_diagnostics(source, &parsed.program, encoding));
    analysis
}

/// The error `osprey --check` prints for a module whose contract lines
/// nothing checks. Implements [TYPES-DISCIPLINE-UNREAD].
fn unread_contracts(
    source: &str,
    uri: &str,
    flavor: osprey_syntax::Flavor,
    encoding: PositionEncoding,
) -> Option<Diagnostic> {
    let file = file_path(uri).unwrap_or_else(|| PathBuf::from(uri));
    let unread = osprey_project::discipline::unread_contracts(&file, source, flavor)?;
    let position = Position {
        line: unread.line.and_then(|line| u32::try_from(line).ok())?,
        column: unread
            .column
            .and_then(|column| u32::try_from(column).ok())?,
    };
    Some(diagnostic(
        source,
        position,
        &unread.message,
        "unread-contracts",
        encoding,
    ))
}

/// One diagnostic per statically-skipped test case, on the `test` call's own
/// line ([TESTING-SKIP-WARNING-STATIC]): a skipped test must be loud in the
/// editor, so these ride alongside whatever errors the file already has. An
/// unparsable file never reaches here — it reports its syntax error alone.
///
/// A skip that names a reason is a Warning; one that names none is an Error
/// ([TESTING-SKIP-REASON]). Both carry the same `test-skipped` code, because
/// they are the same rule reported at two strengths.
fn skip_diagnostics(
    source: &str,
    program: &Program,
    encoding: PositionEncoding,
) -> Vec<Diagnostic> {
    crate::testing::collect_tests(program)
        .iter()
        .filter_map(|case| {
            let report = case.skip_diagnostic()?;
            let pos = case.position.unwrap_or(Position { line: 1, column: 0 });
            let build = if report.unexplained {
                diagnostic
            } else {
                warning
            };
            Some(build(
                source,
                pos,
                &report.message,
                "test-skipped",
                encoding,
            ))
        })
        .collect()
}

/// What the generator refuses of a Lean math source ([MATH-CODE-REFUSALS]).
/// `None` for an Osprey source.
fn math_diagnostics(source: &str, file: &Path, encoding: PositionEncoding) -> Option<Analysis> {
    let refused = osprey_project::math_module(file, source)?.err();
    let refused: Vec<_> = refused.into_iter().collect();
    Some(project_errors(source, file, &refused, encoding).into())
}

/// Where to underline a flavor conflict: the `// osprey: flavor=` marker line
/// itself (1-based), since that is the half of the disagreement the author can
/// edit in this buffer. Falls back to line 1 when no marker is present — which
/// `resolve_flavor` only errors without if the marker names an unknown flavor.
fn marker_position(source: &str) -> Position {
    let line = source
        .lines()
        .position(|l| l.trim_start().starts_with("//") && l.contains("osprey: flavor="))
        .and_then(|i| u32::try_from(i + 1).ok())
        .unwrap_or(1);
    Position { line, column: 0 }
}

fn type_diagnostics(
    source: &str,
    program: &Program,
    flavor: osprey_syntax::Flavor,
    encoding: PositionEncoding,
    prove: Prove<'_>,
) -> Analysis {
    match osprey_types::check_and_publish(program) {
        Ok(checked) => {
            let mut analysis = Analysis::default();
            let warnings = Warnings::of_lone(&checked, program.statements.len(), &|_| false, prove);
            analysis.add_project_warnings(source, &warnings, flavor, encoding, &Some);
            analysis
        }
        Err(errors) => errors
            .iter()
            .map(|e| {
                diagnostic(
                    source,
                    e.position.unwrap_or_default(),
                    &e.message,
                    "type-error",
                    encoding,
                )
            })
            .collect::<Vec<_>>()
            .into(),
    }
}

/// A file no project claims has no checker for the discipline its header
/// names, as `osprey --check` says too. Implements [TYPES-DISCIPLINE-SELECT-LONE].
fn unchecked_discipline(source: &str, uri: &str, encoding: PositionEncoding) -> Option<Analysis> {
    let file = file_path(uri).unwrap_or_else(|| PathBuf::from(uri));
    let errors = osprey_project::discipline::unchecked(&file, source);
    (!errors.is_empty()).then(|| project_errors(source, &file, &errors, encoding).into())
}

/// Single-source assembly for a module-bearing file that no project claims —
/// a standalone script or a file outside the manifest's `source_roots` (test
/// suites in `test/`). Mirrors the CLI's `--check`/`osprey test` path so the
/// editor never reports `unknown identifier` for the file's own modules.
/// `None` for ordinary module-free scripts, which skip assembly entirely.
fn standalone_diagnostics(
    source: &str,
    uri: &str,
    flavor: osprey_syntax::Flavor,
    program: &Program,
    encoding: PositionEncoding,
    prove: Prove<'_>,
) -> Option<Analysis> {
    if !osprey_project::needs_assembly(program) {
        return None;
    }
    let file = file_path(uri).unwrap_or_else(|| PathBuf::from(uri));
    let source_file = osprey_project::SourceFile {
        path: file.clone(),
        flavor,
        source: source.to_string(),
        program: program.clone(),
        discipline: None,
    };
    Some(assembly_diagnostics(
        osprey_project::assemble_one(source_file),
        source,
        &file,
        encoding,
        prove,
    ))
}

/// Map an assembly outcome to diagnostics for the open `file`: type errors on
/// success, project errors on failure.
fn assembly_diagnostics(
    assembled: Result<AssembledProject, Vec<ProjectError>>,
    source: &str,
    file: &Path,
    encoding: PositionEncoding,
    prove: Prove<'_>,
) -> Analysis {
    match assembled {
        Ok(project) => match osprey_types::check_and_publish(&project.program) {
            Ok(checked) => {
                let contract = |symbol: &str| project.exported_member(symbol);
                let declarations = project.program.statements.len();
                let warnings = Warnings::of_lone(&checked, declarations, &contract, prove);
                assembled_type_errors(source, file, &project, &[], &warnings, encoding)
            }
            Err(errors) => assembled_type_errors(
                source,
                file,
                &project,
                &errors,
                &Warnings::default(),
                encoding,
            ),
        },
        Err(errors) => project_errors(source, file, &errors, encoding).into(),
    }
}

/// Build one error diagnostic spanning the offending line from `pos` onward.
fn diagnostic(
    source: &str,
    pos: Position,
    message: &str,
    code: &str,
    encoding: PositionEncoding,
) -> Diagnostic {
    ranged(source, pos, Severity::Error, message, code, encoding)
}

/// Build one warning diagnostic spanning the offending line from `pos` onward;
/// [`leveled`] then sets the project's level for its rule.
pub(crate) fn warning(
    source: &str,
    pos: Position,
    message: &str,
    code: &str,
    encoding: PositionEncoding,
) -> Diagnostic {
    ranged(source, pos, Severity::Warning, message, code, encoding)
}

fn ranged(
    source: &str,
    pos: Position,
    severity: Severity,
    message: &str,
    code: &str,
    encoding: PositionEncoding,
) -> Diagnostic {
    let line = pos.line.saturating_sub(1);
    let line_text = nth_line(source, line);
    // `pos.column` is a byte offset; re-measure the line prefix in
    // the selected encoding before it crosses the wire. [LSP-ENCODING]
    let start = byte_col_to_encoding(line_text, pos.column, encoding);
    let end = line_text
        .map_or(0, |l| crate::text::measure(l, encoding))
        .max(start.saturating_add(1));
    Diagnostic::new(severity, message, (line, start, line, end))
        .with_source(SOURCE)
        .with_code(code)
}

/// Zero-based `line`'s text, or `None` if absent.
fn nth_line(source: &str, line: u32) -> Option<&str> {
    usize::try_from(line)
        .ok()
        .and_then(|i| source.lines().nth(i))
}

/// Convert a byte column within `line` into `encoding`'s character units.
fn byte_col_to_encoding(line: Option<&str>, byte_col: u32, encoding: PositionEncoding) -> u32 {
    let Some(line) = line else {
        return byte_col;
    };
    let idx = usize::try_from(byte_col).unwrap_or(usize::MAX);
    line.get(..idx)
        .map_or(byte_col, |prefix| crate::text::measure(prefix, encoding))
}

#[cfg(test)]
pub(crate) fn assert_redundant_annotations(
    actual: &[Diagnostic],
    expected: &[(&str, crate::model::Span)],
) {
    let expected: Vec<_> = expected
        .iter()
        .map(|(message, range)| ("redundant-annotation", *message, *range))
        .collect();
    assert_warnings(actual, &expected);
}

#[cfg(test)]
fn assert_warnings(actual: &[Diagnostic], expected: &[(&str, &str, crate::model::Span)]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?}");
    for (diagnostic, (rule, message, range)) in actual.iter().zip(expected) {
        assert_eq!(diagnostic.severity, Severity::Warning, "{diagnostic:?}");
        assert_eq!(diagnostic.code.as_deref(), Some(*rule));
        assert_eq!(diagnostic.source.as_deref(), Some("osprey"));
        assert_eq!(diagnostic.message, *message);
        assert_eq!(diagnostic.range, *range, "{diagnostic:?}");
    }
}

#[cfg(test)]
#[path = "diagnostics/builtin_type_name_tests.rs"]
mod builtin_type_name_tests;
#[cfg(test)]
#[path = "diagnostics/error_model_extra_tests.rs"]
mod error_model_extra_tests;
#[cfg(test)]
#[path = "diagnostics/error_model_tests.rs"]
mod error_model_tests;
mod project;
#[cfg(test)]
#[path = "diagnostics/tests.rs"]
mod tests;
pub(crate) use project::manifest_errors;
#[cfg(all(test, unix))]
use project::project_load_errors;
use project::{assembled_type_errors, project_diagnostics, project_errors};
