//! Deterministic project assembly orchestration.

use crate::contribution;
use crate::{collect, imports, resolve};
use crate::{AssembledProject, ProjectConfig, ProjectError, SourceFile, SourceMetadata};
use osprey_ast::{Position, Stmt};
use std::borrow::Borrow;
use std::path::Path;

pub(crate) fn assemble<S: Borrow<SourceFile>>(
    config: &ProjectConfig,
    sources: &[S],
) -> Result<AssembledProject, Vec<ProjectError>> {
    if sources.is_empty() {
        return Err(vec![ProjectError {
            message: "the project contains no Osprey source files".to_string(),
            path: None,
            line: None,
            column: None,
        }]);
    }
    let (rebased, metadata, mut errors) = rebase(sources);
    let cell_sources = choose_cell_sources(config, &rebased, &metadata, &mut errors);
    let contributions = contribution::extract(config, &rebased);
    let (graph, mut collection_errors) = collect::collect(&contributions, &metadata, cell_sources);
    errors.append(&mut collection_errors);
    let (scopes, mut import_errors) = imports::build(config, &contributions, &graph, &metadata);
    errors.append(&mut import_errors);
    let [Some(entry_source), _] = cell_sources else {
        return Err(errors);
    };
    let flatten = |transparent| {
        resolve::flatten(
            &contributions,
            &scopes,
            &graph,
            entry_source,
            &metadata,
            transparent,
        )
    };
    let mut resolution = flatten(false);
    errors.append(&mut resolution.errors);
    let backend = resolution.opaque_aliases.then(|| flatten(true));
    // Expansion reports what a nominal alias cannot: a cycle through itself.
    for error in backend.iter().flat_map(|backend| &backend.errors) {
        if !errors.contains(error) {
            errors.push(error.clone());
        }
    }
    if errors.is_empty() {
        let state_boundaries = crate::advice::boundaries(&graph, &metadata);
        let warnings = crate::advice::warnings(
            config,
            &contributions,
            &graph,
            &metadata,
            &state_boundaries,
            &resolution.used_imports,
            &resolution.referenced,
        );
        Ok(AssembledProject {
            source_dependencies: resolution.source_dependencies,
            method_candidates: resolution.method_candidates,
            warnings,
            state_boundaries,
            program: resolution.program,
            backend: backend.map(|backend| backend.program),
            entry_prologue: resolution.entry_prologue,
            entry_source,
            sources: metadata,
            source_name_by_mangled: resolution.source_names,
            public_api: public_api(&graph),
            documentation_bindings: resolution.documentation_bindings,
        })
    } else {
        Err(errors)
    }
}

fn public_api(graph: &crate::model::ProjectGraph) -> std::collections::BTreeMap<String, bool> {
    graph
        .declarations
        .iter()
        .filter(|(key, info)| {
            info.visibility == osprey_ast::Visibility::Exported
                && (1..key.path.len()).all(|length| {
                    let parent = crate::model::SymbolKey::new(
                        &key.namespace,
                        key.path.iter().take(length).cloned().collect(),
                    );
                    graph
                        .declarations
                        .get(&parent)
                        .is_none_or(|owner| owner.visibility == osprey_ast::Visibility::Exported)
                })
        })
        .map(|(key, info)| (key.source_name(), info.opaque))
        .collect()
}

fn rebase<S: Borrow<SourceFile>>(
    sources: &[S],
) -> (Vec<SourceFile>, Vec<SourceMetadata>, Vec<ProjectError>) {
    let mut sorted: Vec<SourceFile> = sources.iter().map(|s| s.borrow().clone()).collect();
    sorted.sort_by(|left, right| left.path.cmp(&right.path));
    let mut offset = 0_u32;
    let mut metadata = Vec::with_capacity(sorted.len());
    let mut errors = Vec::new();
    for (index, source) in sorted.iter_mut().enumerate() {
        let Some(placed) = place(index, source, offset) else {
            errors.push(range_error(&source.path));
            continue;
        };
        offset = placed.global_line_end;
        metadata.push(placed);
    }
    (sorted, metadata, errors)
}

/// Move `source` to the lines after `offset`; `None` past the last line a
/// position can name.
fn place(index: usize, source: &mut SourceFile, offset: u32) -> Option<SourceMetadata> {
    let lines = u32::try_from(source.source.lines().count().max(1)).ok()?;
    let end = offset.checked_add(lines)?;
    osprey_ast::span::offset_program(&mut source.program, offset);
    Some(SourceMetadata {
        index,
        path: source.path.clone(),
        flavor: source.flavor,
        source: source.source.clone(),
        global_line_start: offset.checked_add(1)?,
        global_line_end: end,
        discipline: source.discipline.clone(),
    })
}

fn range_error(path: &Path) -> ProjectError {
    ProjectError {
        message: "source line range exceeds the compiler position space".to_string(),
        path: Some(path.to_path_buf()),
        line: None,
        column: None,
    }
}

fn choose_entry(
    config: &ProjectConfig,
    sources: &[SourceFile],
    metadata: &[SourceMetadata],
    errors: &mut Vec<ProjectError>,
) -> Option<usize> {
    // Independent of HOW the entry is chosen: a source declaring both entries is
    // ill-formed whether or not it is the one selected.
    report_entry_conflicts(sources, metadata, errors);
    if let Some(configured) = &config.entry {
        let candidates = named_sources(config, configured, metadata);
        return unique_entry(&candidates, configured.to_string_lossy().as_ref(), errors);
    }
    let mains = selected_sources(sources, |source| {
        has_namespace_main(&source.program.statements)
    });
    if !mains.is_empty() {
        return unique_entry(&mains, "a namespace-level `main`", errors);
    }
    let executable = selected_sources(sources, |source| has_executable(&source.program.statements));
    if !executable.is_empty() {
        return unique_entry(&executable, "top-level executable statements", errors);
    }
    // Nothing has a `main` or anything to execute, but something is declared: a library, such
    // as a package, runs nothing, so its first source stands as the nominal entry and the entry
    // prologue stays empty. A project that declares nothing still has no entry to infer.
    if sources
        .iter()
        .any(|source| declares(&source.program.statements))
    {
        return Some(0);
    }
    errors.push(ProjectError {
        message: "cannot infer an entry source; configure `[project].entry`".to_string(),
        path: None,
        line: None,
        column: None,
    });
    None
}

/// Whether any statement inside `statements` (recursing into namespaces) matches `pred`.
fn any_in_namespaces(statements: &[Stmt], pred: &impl Fn(&Stmt) -> bool) -> bool {
    statements.iter().any(|statement| match statement {
        Stmt::Namespace { body, .. } => any_in_namespaces(body, pred),
        other => pred(other),
    })
}

/// Whether a source declares anything beyond its namespaces and imports.
fn declares(statements: &[Stmt]) -> bool {
    any_in_namespaces(statements, &|s| !matches!(s, Stmt::Import(_)))
}

/// The indexes of the sources `selected` picks, in source order.
fn selected_sources(sources: &[SourceFile], selected: impl Fn(&SourceFile) -> bool) -> Vec<usize> {
    sources
        .iter()
        .enumerate()
        .filter(|(_, source)| selected(source))
        .map(|(index, _)| index)
        .collect()
}

/// The sources whose file scopes may hold cells: the entry, then its host if it has one.
fn choose_cell_sources(
    config: &ProjectConfig,
    sources: &[SourceFile],
    metadata: &[SourceMetadata],
    errors: &mut Vec<ProjectError>,
) -> [Option<usize>; 2] {
    let entry = choose_entry(config, sources, metadata, errors);
    [entry, choose_host(config, metadata, errors)]
}

/// The sources at the path `configured` names in the manifest.
fn named_sources(
    config: &ProjectConfig,
    configured: &Path,
    metadata: &[SourceMetadata],
) -> Vec<usize> {
    let resolved = crate::paths::canonical(config.directory.join(configured)).ok();
    metadata
        .iter()
        .filter(|source| match &resolved {
            Some(named) => crate::paths::canonical(&source.path).is_ok_and(|path| path == *named),
            None => source.path == *configured || source.path.ends_with(configured),
        })
        .map(|source| source.index)
        .collect()
}

/// The source `[project].host` names, which may hold cells beside the entry ([MODULES-HOST-SOURCE]).
fn choose_host(
    config: &ProjectConfig,
    metadata: &[SourceMetadata],
    errors: &mut Vec<ProjectError>,
) -> Option<usize> {
    let configured = config.host.as_deref()?;
    let candidates = named_sources(config, configured, metadata);
    unique_source("host", &candidates, &configured.to_string_lossy(), errors)
}

fn unique_entry(
    candidates: &[usize],
    description: &str,
    errors: &mut Vec<ProjectError>,
) -> Option<usize> {
    unique_source("entry", candidates, description, errors)
}

/// The one candidate for the source that has the part `role` in the project.
fn unique_source(
    role: &str,
    candidates: &[usize],
    description: &str,
    errors: &mut Vec<ProjectError>,
) -> Option<usize> {
    let problem = match candidates {
        [source] => return Some(*source),
        [] => "was not found",
        _ => "is ambiguous",
    };
    errors.push(ProjectError {
        message: format!("{role} source `{description}` {problem}"),
        path: None,
        line: None,
        column: None,
    });
    None
}

pub(crate) fn has_namespace_main(statements: &[Stmt]) -> bool {
    any_in_namespaces(
        statements,
        &|s| matches!(s, Stmt::Function { name, .. } if name == "main"),
    )
}

/// A source declaring `main` AND a top-level executable statement declares TWO
/// entries [MODULES-ENTRYPOINT] — `choose_entry`'s `main` and executable-
/// statement candidates would both select it, and only one could run.
///
/// The type checker rejects this for a plain source, but a source carrying a
/// namespace routes through assembly instead, where the check was missing: both
/// entries were kept and BOTH ran — the statement first, then `main` — the
/// exact situation the rule exists to prevent.
fn report_entry_conflicts(
    sources: &[SourceFile],
    metadata: &[SourceMetadata],
    errors: &mut Vec<ProjectError>,
) {
    for (index, source) in sources.iter().enumerate() {
        let statements = &source.program.statements;
        if !has_namespace_main(statements) || !has_top_level_statement(statements) {
            continue;
        }
        errors.push(ProjectError {
            message: osprey_ast::ENTRY_CONFLICT.to_string(),
            path: metadata.get(index).map(|entry| entry.path.clone()),
            line: None,
            column: None,
        });
    }
}

/// An executable statement at file scope. A `let`/`mut` DECLARATION is not one
/// — it initialises a binding wherever the entry is — so this is narrower than
/// [`has_executable`], which only asks whether a source could be an entry.
fn has_top_level_statement(statements: &[Stmt]) -> bool {
    any_in_namespaces(statements, &|s| {
        matches!(s, Stmt::Expr { .. } | Stmt::Assignment { .. })
    })
}

pub(crate) fn has_executable(statements: &[Stmt]) -> bool {
    any_in_namespaces(statements, &|s| {
        matches!(
            s,
            Stmt::Expr { .. } | Stmt::Assignment { .. } | Stmt::Let { mutable: true, .. }
        )
    })
}

pub(crate) fn source_error(
    sources: &[SourceMetadata],
    source: usize,
    position: Option<Position>,
    message: impl Into<String>,
) -> ProjectError {
    let message = message.into();
    if let Some(metadata) = sources.get(source) {
        ProjectError::source(metadata, position, message)
    } else {
        ProjectError {
            message,
            path: None,
            line: None,
            column: None,
        }
    }
}
