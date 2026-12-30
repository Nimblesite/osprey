//! CLI-facing project input and source-location handling.

use crate::target::Target;
use osprey_ast::{Position, Program};
use osprey_project::{discipline, AssembledProject, ProjectConfig, ProjectError, SourceFile};
use osprey_syntax::Flavor;
use std::path::{Path, PathBuf};

mod coverage;
mod dependencies;
mod enclosing;
mod foreign;
mod owned_suite;

/// A parsed script or an assembled multi-file project ready for dispatch.
#[derive(Debug)]
pub(crate) struct CompilationInput {
    unit: CompilationUnit,
    source: String,
    display_path: String,
    debug_path: String,
    output: OutputDefault,
    example_warnings: Option<Vec<osprey_types::TypeWarning>>,
    /// The flavor a script was parsed in, when the caller chose it over its extension.
    flavor: Option<Flavor>,
}

#[derive(Debug)]
enum CompilationUnit {
    Script(Box<Program>),
    Project(Box<AssembledProject>),
}

#[derive(Debug)]
enum OutputDefault {
    Source(String),
    Project { root: PathBuf, name: String },
}

impl CompilationInput {
    /// Documentation resolves every module without requiring an application entry.
    /// The selected source supplies assembly context; no application code is run.
    pub(crate) fn documentation_project(
        path: &str,
        config: &ProjectConfig,
        sources: &[SourceFile],
    ) -> Result<Self, Vec<ProjectError>> {
        let mut config = config.clone();
        if config.entry.is_none() {
            config.entry = sources.first().map(|source| source.path.clone());
        }
        Self::assembled_source(path, &config, sources)
    }

    /// Assemble `sources` under `config` into the input whose output defaults
    /// to the source itself at `path`.
    fn assembled_source(
        path: &str,
        config: &ProjectConfig,
        sources: &[SourceFile],
    ) -> Result<Self, Vec<ProjectError>> {
        let assembled = osprey_project::assemble(config, sources)?;
        let source = aggregate_sources(&assembled);
        Ok(Self::assembled(
            assembled,
            source,
            path.to_string(),
            OutputDefault::Source(path.to_string()),
        ))
    }

    /// Preserve the historical single-file path for an ordinary script.
    pub(crate) fn script(path: &str, source: String, program: Program) -> Self {
        Self {
            unit: CompilationUnit::Script(Box::new(program)),
            source,
            display_path: path.to_string(),
            debug_path: path.to_string(),
            output: OutputDefault::Source(path.to_string()),
            example_warnings: None,
            flavor: None,
        }
    }

    /// The same script, parsed in `flavor`: its source warnings follow that flavor's rules.
    pub(crate) fn in_flavor(self, flavor: Flavor) -> Self {
        Self {
            flavor: Some(flavor),
            ..self
        }
    }

    /// The checked program contains the example's context after inlining.
    /// Its source warnings come from the authored snippet. [TYPE-WARNINGS-REPEATED-LITERAL]
    pub(crate) fn doctest(
        path: &str,
        source: String,
        program: Program,
        example_warnings: Vec<osprey_types::TypeWarning>,
    ) -> Self {
        Self {
            example_warnings: Some(example_warnings),
            ..Self::script(path, source, program)
        }
    }

    /// Assemble one module-aware source without sweeping up sibling files.
    pub(crate) fn one_source(
        path: &str,
        flavor: Flavor,
        source: String,
        program: Program,
    ) -> Result<Self, Vec<ProjectError>> {
        let source_file = SourceFile {
            path: spelled_path(Path::new(path)),
            flavor,
            source: source.clone(),
            program,
            discipline: None,
        };
        let assembled = osprey_project::assemble_one(source_file)?;
        Ok(Self::assembled(
            assembled,
            source,
            path.to_string(),
            OutputDefault::Source(path.to_string()),
        ))
    }

    /// Load a directory project or a path to its `osprey.toml` manifest.
    pub(crate) fn load_project(path: &str) -> Result<Self, Vec<ProjectError>> {
        let selected = Path::new(path);
        if selected.file_name().and_then(|name| name.to_str()) == Some("osprey.toml")
            && !selected.is_file()
        {
            return Err(vec![ProjectError {
                message: "manifest does not exist".to_string(),
                path: Some(selected.to_path_buf()),
                line: None,
                column: None,
            }]);
        }
        let root = project_root(selected);
        let assembled = osprey_project::load_and_assemble(&root)?;
        let source = aggregate_sources(&assembled);
        let name = project_name(&root);
        Ok(Self::assembled(
            assembled,
            source,
            root.display().to_string(),
            OutputDefault::Project { root, name },
        ))
    }

    fn assembled(
        assembled: AssembledProject,
        source: String,
        display_path: String,
        output: OutputDefault,
    ) -> Self {
        let debug_path = assembled.entry().map_or_else(
            || display_path.clone(),
            |entry| entry.path.display().to_string(),
        );
        Self {
            unit: CompilationUnit::Project(Box::new(assembled)),
            source,
            display_path,
            debug_path,
            output,
            example_warnings: None,
            flavor: None,
        }
    }

    /// Whether this input is a directory project, whose modules share one
    /// flattened line numbering that [`Self::location`] maps back per file.
    pub(crate) fn is_project(&self) -> bool {
        matches!(self.unit, CompilationUnit::Project(_))
    }

    /// The flavor-neutral program the checker and every source-level tool read.
    pub(crate) fn program(&self) -> &Program {
        match &self.unit {
            CompilationUnit::Script(program) => program,
            CompilationUnit::Project(project) => &project.program,
        }
    }

    /// The program code generation lowers. A project's opaque aliases are
    /// expanded to their representations there ([MODULES-OPAQUE-TYPES]).
    pub(crate) fn backend_program(&self) -> &Program {
        match &self.unit {
            CompilationUnit::Script(program) => program,
            CompilationUnit::Project(project) => project.backend_program(),
        }
    }

    /// Every per-file warning, read from each source as written: project
    /// assembly flattens modules away, so the flattened program cannot say
    /// what was exported or which file repeats a literal. Positions land in
    /// the flattened space, like every other warning's ([DOC-EXPORT-REQUIRED],
    /// [TYPE-WARNINGS-REPEATED-LITERAL], [LINT-NESTING-LAMBDA]).
    pub(crate) fn source_warnings(&self) -> Vec<osprey_types::TypeWarning> {
        if let Some(warnings) = &self.example_warnings {
            return warnings.clone();
        }
        let CompilationUnit::Project(project) = &self.unit else {
            return osprey_syntax::resolve_flavor(self.flavor, &self.display_path, &self.source)
                .map_or_else(
                    |_| Vec::new(),
                    |flavor| {
                        osprey_types::source_warnings(
                            self.program(),
                            &self.source,
                            flavor,
                            Path::new(&self.display_path),
                        )
                    },
                );
        };
        project.sources.iter().flat_map(file_warnings).collect()
    }

    /// One warning per module whose contract lines nothing checks
    /// ([TYPES-DISCIPLINE-UNREAD]). An example's module answers for itself.
    pub(crate) fn unread_contracts(&self) -> Vec<ProjectError> {
        if self.example_warnings.is_some() {
            return Vec::new();
        }
        let CompilationUnit::Project(project) = &self.unit else {
            return osprey_syntax::resolve_flavor(self.flavor, &self.display_path, &self.source)
                .ok()
                .and_then(|flavor| {
                    discipline::unread_contracts(
                        Path::new(&self.display_path),
                        &self.source,
                        flavor,
                    )
                })
                .into_iter()
                .collect();
        };
        project
            .sources
            .iter()
            .filter(|module| module.discipline.is_none())
            .filter_map(|module| {
                discipline::unread_contracts(&module.path, &module.source, module.flavor)
            })
            .collect()
    }

    /// All original source text used to discover project-wide link directives.
    pub(crate) fn source(&self) -> &str {
        &self.source
    }

    /// User-facing path label for diagnostics that have no precise source.
    pub(crate) fn display_path(&self) -> &str {
        &self.display_path
    }

    /// Entry source used for the backend's single-file debug metadata API.
    pub(crate) fn debug_path(&self) -> &str {
        &self.debug_path
    }

    pub(crate) fn debug_source(&self) -> osprey_codegen::DebugSource {
        let mut source = osprey_codegen::DebugSource::from_path(self.debug_path());
        if let Some(project) = self.project() {
            source.ranges = project
                .sources
                .iter()
                .map(|s| (s.global_line_start, s.global_line_end, s.path.clone()))
                .collect();
        }
        source
    }

    /// Resolve a flattened checker position to the physical file it was
    /// written in, with that file's own line number.
    pub(crate) fn location(&self, position: Position) -> (String, u32, u32) {
        if let CompilationUnit::Project(project) = &self.unit
            && let Some((source, line)) = project.source_at_line(position.line)
        {
            return (source.path.display().to_string(), line, position.column);
        }
        (self.display_path.clone(), position.line, position.column)
    }

    /// Format a flattened checker location using its physical source file.
    /// A position inside a discipline's erased module is that checker's
    /// fault: the message becomes a `discipline-error` naming the discipline,
    /// never a type error in code the user wrote ([TYPES-DISCIPLINE-SEAM]).
    pub(crate) fn diagnostic(&self, position: Option<Position>, message: &str) -> String {
        let Some(position) = position else {
            return format!("{}: {message}", self.display_path);
        };
        let (path, line, column) = self.location(position);
        match self.discipline_at(position) {
            Some(name) => format!(
                "{path}:{line}:{column}: {}: the erased module written by discipline `{name}` \
                 does not satisfy its own signature: {message}",
                discipline::ERROR_PREFIX
            ),
            None => format!("{path}:{line}:{column}: {message}"),
        }
    }

    fn discipline_at(&self, position: Position) -> Option<&str> {
        let CompilationUnit::Project(project) = &self.unit else {
            return None;
        };
        project
            .source_at_line(position.line)
            .and_then(|(source, _)| source.discipline.as_deref())
    }

    /// Render symbols with source-level qualified names where assembly mangled them.
    pub(crate) fn symbols_json(&self) -> String {
        let json = osprey_lsp::symbols_json(self.program());
        let CompilationUnit::Project(project) = &self.unit else {
            return json;
        };
        project_symbols_json(json, project, &project.program)
    }

    /// Include constants removed by assembly when presenting documentation types.
    pub(crate) fn documentation_symbols_json(&self) -> String {
        let CompilationUnit::Project(project) = &self.unit else {
            return self.symbols_json();
        };
        let program = project.source_program();
        project_symbols_json(osprey_lsp::symbols_json(&program), project, &program)
    }

    /// The finalized module API, including signature exports and opaque types.
    pub(crate) fn public_api(&self) -> Option<&std::collections::BTreeMap<String, bool>> {
        match &self.unit {
            CompilationUnit::Project(project) => Some(&project.public_api),
            CompilationUnit::Script(_) => None,
        }
    }

    /// The functions a library build publishes as C exports: those the entry
    /// source declares, or none but the entry with `--entry-only`. A script
    /// is its own entry source. Implements [IOS-HOST-ABI].
    pub(crate) fn export_scope(&self, entry_only: bool) -> crate::ios_abi::ExportScope {
        if entry_only {
            return crate::ios_abi::ExportScope::EntryOnly;
        }
        crate::ios_abi::ExportScope::EntrySource(match &self.unit {
            CompilationUnit::Project(project) => project
                .entry()
                .map(|entry| entry.global_line_start..=entry.global_line_end),
            CompilationUnit::Script(_) => None,
        })
    }

    /// Whether `symbol` is an exported module member, whose signature is API.
    pub(crate) fn exported_member(&self, symbol: &str) -> bool {
        match &self.unit {
            CompilationUnit::Project(project) => project.exported_member(symbol),
            CompilationUnit::Script(_) => false,
        }
    }

    /// Global line ranges of assembled sources that belong to ANOTHER project's
    /// manifest (outside this project's root, inside an `osprey.toml` that
    /// lists them). Those sites are proved when their own project is checked
    /// ([ANALYZER-PERF-ROOTS]). A source the enclosing manifest does not list
    /// has no other project to prove it, so it is this one's (#694).
    pub(crate) fn foreign_project_ranges(&self) -> Vec<(u32, u32)> {
        let (CompilationUnit::Project(project), OutputDefault::Project { root, .. }) =
            (&self.unit, &self.output)
        else {
            return Vec::new();
        };
        let norm_root = normalize_path(root);
        let mut manifests = foreign::Manifests::new();
        project
            .sources
            .iter()
            .filter(|source| {
                let path = normalize_path(&source.path);
                !path.starts_with(&norm_root)
                    && osprey_project::project_root(&path).is_some_and(|owner| {
                        normalize_path(&owner) != norm_root
                            && foreign::lists_source(&mut manifests, &owner, &path)
                    })
            })
            .map(|source| (source.global_line_start, source.global_line_end))
            .collect()
    }

    /// The levels this input's project sets for every rule ([LINT-LEVELS]).
    pub(crate) fn lint_levels(&self) -> osprey_types::LintLevels {
        ProjectConfig::lint_levels(Path::new(&self.display_path))
    }

    /// The assembled project, or `None` when this input is a plain script.
    fn project(&self) -> Option<&AssembledProject> {
        match &self.unit {
            CompilationUnit::Project(project) => Some(project),
            CompilationUnit::Script(_) => None,
        }
    }

    pub(crate) fn project_warnings(&self) -> &[osprey_project::ProjectWarning] {
        self.project().map_or(&[], |p| p.warnings.as_slice())
    }

    pub(crate) fn state_boundaries(&self) -> &[osprey_project::StateBoundary] {
        self.project()
            .map_or(&[], |p| p.state_boundaries.as_slice())
    }

    /// Honor `-o`; otherwise put project artifacts beside the manifest and
    /// retain the historical current-directory source stem for scripts.
    pub(crate) fn output_path(&self, explicit: Option<&str>, target: &Target) -> PathBuf {
        if let Some(path) = explicit {
            return PathBuf::from(path);
        }
        match &self.output {
            OutputDefault::Source(path) => artifact(Path::new(path), target, false),
            OutputDefault::Project { root, name } => artifact(&root.join(name), target, true),
        }
    }
}

/// Whether a positional path selects project mode without a subcommand.
pub(crate) fn is_project_path(path: &str) -> bool {
    let path = Path::new(path);
    path.is_dir() || path.file_name().and_then(|name| name.to_str()) == Some("osprey.toml")
}

/// Module-bearing single files need resolver/flattening; ordinary scripts must
/// bypass it so their existing IR and debugger symbol names remain exact.
pub(crate) use osprey_project::needs_assembly;

/// Render a loader/resolver failure in the compiler's standard diagnostic form.
pub(crate) fn format_project_error(error: &ProjectError, fallback: &str) -> String {
    let path = error
        .path
        .as_deref()
        .map_or_else(|| fallback.to_string(), |path| path.display().to_string());
    match (error.line, error.column) {
        (Some(line), Some(column)) => format!("{path}:{line}:{column}: {}", error.message),
        (Some(line), None) => format!("{path}:{line}: {}", error.message),
        (None, _) => format!("{path}: {}", error.message),
    }
}

/// Preserve source order and diagnostic formatting when reporting several failures.
pub(crate) fn format_project_errors(errors: &[ProjectError], fallback: &str) -> String {
    errors
        .iter()
        .map(|error| format_project_error(error, fallback))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn project_root(path: &Path) -> PathBuf {
    let root = if path.is_dir() {
        path
    } else {
        path.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    };
    // Spelled, not canonical: every source path joins onto this root and its
    // debug metadata must name the files as the editor opened them (#499).
    osprey_project::paths::lexical(&spelled_path(root))
}

fn normalize_path(path: &Path) -> PathBuf {
    osprey_project::paths::canonical_or_given(path)
}

/// The absolute form of a source path with its symlinks kept as written: debug
/// metadata must name the file the editor opened, because LLDB matches a
/// breakpoint's path literally. Implements [DEBUGGER-SOURCE-MAP].
fn spelled_path(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// One file's advice, read from the file as written, at flattened lines.
fn file_warnings(source: &osprey_project::SourceMetadata) -> Vec<osprey_types::TypeWarning> {
    let parsed = osprey_syntax::parse_program_for_advice(&source.source, source.flavor);
    osprey_types::source_warnings(&parsed.program, &source.source, source.flavor, &source.path)
        .into_iter()
        .map(|mut warning| {
            if let Some(position) = &mut warning.position {
                position.line = source.global_line(position.line);
            }
            warning
        })
        .collect()
}

fn aggregate_sources(project: &AssembledProject) -> String {
    project
        .sources
        .iter()
        .map(|source| source.source.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn project_name(root: &Path) -> String {
    let manifest = root.join("osprey.toml");
    let config = std::fs::read_to_string(&manifest)
        .ok()
        .and_then(|source| ProjectConfig::parse(&source, &manifest).ok())
        .unwrap_or_else(|| ProjectConfig::for_root(root));
    config.name
}

fn project_symbols_json(json: String, project: &AssembledProject, program: &Program) -> String {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&json) else {
        return json;
    };
    let symbols = osprey_lsp::analysis::collect_symbols(program);
    let Some(entries) = value.as_array_mut() else {
        return json;
    };
    for (entry, symbol) in entries.iter_mut().zip(&symbols) {
        update_project_symbol(entry, symbol, project);
    }
    serde_json::to_string(&value).unwrap_or(json)
}

fn update_project_symbol(
    entry: &mut serde_json::Value,
    symbol: &osprey_lsp::analysis::SymbolInfo,
    project: &AssembledProject,
) {
    restore_mangled_values(entry);
    let Some(object) = entry.as_object_mut() else {
        return;
    };
    if let Some(source_name) = project.source_name_by_mangled.get(&symbol.name) {
        drop(object.insert("name".to_string(), source_name.clone().into()));
    }
    let Some(position) = symbol.position else {
        return;
    };
    let Some((source, line)) = project.source_at_line(position.line) else {
        return;
    };
    drop(object.insert("line".to_string(), line.into()));
    drop(object.insert("path".to_string(), source.path.display().to_string().into()));
}

/// Show source names in every text of `value`, in one pass over each.
fn restore_mangled_values(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::String(text) => {
            *text = osprey_ast::symbol::demangle_message(text).into_owned();
        }
        serde_json::Value::Array(values) => values.iter_mut().for_each(restore_mangled_values),
        serde_json::Value::Object(object) => object.values_mut().for_each(restore_mangled_values),
        serde_json::Value::Null | serde_json::Value::Bool(_) | serde_json::Value::Number(_) => {}
    }
}

fn artifact(base: &Path, target: &Target, keep_parent: bool) -> PathBuf {
    let output = if keep_parent {
        base.to_path_buf()
    } else {
        PathBuf::from(
            base.file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("osprey_out"),
        )
    };
    let extension = target.extension();
    let mut artifact = output.into_os_string();
    artifact.push(extension);
    PathBuf::from(artifact)
}

#[cfg(test)]
mod tests;
