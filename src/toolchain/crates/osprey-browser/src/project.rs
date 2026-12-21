//! Assemble a project whose source files are supplied by the browser.

use osprey_ast::Position;
use osprey_project::{AssembledProject, ProjectConfig, ProjectError};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

type SourceTexts = Vec<(String, String)>;

pub(super) fn compile(runtime: &[u8], request: &str) -> Result<Vec<u8>, String> {
    let (manifest, texts): (String, SourceTexts) = serde_json::from_str(request)
        .map_err(|error| format!("Invalid project bundle: {error}"))?;
    let root = Path::new("/project");
    let config = ProjectConfig::parse(&manifest, &root.join("osprey.toml")).map_err(diagnostics)?;
    super::require_hm(config.types.as_deref())?;
    let texts = project_paths(root, texts)?;
    let sources = osprey_project::parse_texts(texts, &config)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(diagnostics)?;
    let project = osprey_project::assemble(&config, &sources).map_err(diagnostics)?;
    compile_assembled(&project, "osprey.toml", runtime)
}

pub(super) fn compile_assembled(
    project: &AssembledProject,
    fallback: &str,
    runtime: &[u8],
) -> Result<Vec<u8>, String> {
    // Match the CLI check. Appending documentation-only bindings forces a second
    // type check even when codegen consumes this exact program.
    super::program_module(
        &project.program,
        project.backend_program(),
        runtime,
        |position, message| {
            let mapped = position.and_then(|p| {
                project
                    .source_at_line(p.line)
                    .map(|(source, line)| (source, Position { line, ..p }))
            });
            match mapped {
                Some((source, local)) => super::diagnostic(
                    &source.path.to_string_lossy(),
                    &source.source,
                    Some(local),
                    message,
                ),
                None => super::diagnostic(fallback, "", position, message),
            }
        },
    )
}

fn project_paths(root: &Path, texts: SourceTexts) -> Result<Vec<(PathBuf, String)>, String> {
    let mut seen = BTreeSet::new();
    texts
        .into_iter()
        .map(|(filename, source)| {
            let path = Path::new(&filename);
            if path.as_os_str().is_empty()
                || !path
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
                || !matches!(
                    path.extension().and_then(|ext| ext.to_str()),
                    Some("dart" | "ospml" | "osp" | "py" | "ts")
                )
                || !seen.insert(path.to_path_buf())
            {
                return Err(format!(
                    "Invalid or duplicate project source path: {filename}"
                ));
            }
            super::require_hm(osprey_syntax::discipline_marker(&source))?;
            Ok((root.join(path), source))
        })
        .collect()
}

fn diagnostics(errors: Vec<ProjectError>) -> String {
    super::lines(errors.into_iter().map(|error| {
        let path = error
            .path
            .as_deref()
            .and_then(Path::to_str)
            .unwrap_or("osprey.toml");
        super::project_diagnostic(path, &error)
    }))
}
