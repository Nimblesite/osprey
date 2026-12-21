//! Osprey project loading and module resolution.
//!
//! The project layer is the only phase allowed to know physical source paths.
//! It parses mixed `.osp`/`.ospml` inputs, assembles logical namespace
//! contributions, resolves module imports, and emits one flavor-neutral
//! canonical program for checking and code generation. Implements
//! [MODULES-MODEL], [MODULES-PATH-INDEPENDENCE], [MODULES-PROJECT], and
//! [FLAVOR-INTEROP].

mod advice;
mod annotation;
mod assemble;
mod collect;
mod collect_support;
mod constructor_resolve;
mod contract;
mod contribution;
mod dart_packages;
pub mod discipline;
mod effect_guard;
mod field_resolve;
mod imports;
mod manifest;
mod manifest_codec;
mod math;
mod model;
mod name_resolve;
mod opaque;
pub mod paths;
mod patterns;
mod purity;
pub use purity::constant_bindings;
mod resolve;
mod rewrite;
mod signature_collect;
mod source;
pub use source::{opted_in_source, project_root};
mod source_dependencies;
pub use source_dependencies::SourceDependency;
mod state;
mod state_support;
mod symbol_rewrite;
pub mod trusted_ledger;
pub mod trusted_model;
mod type_rewrite;
mod unused_imports;
mod workspace;

pub use advice::{ProjectWarning, StateBoundary};
pub use manifest::{parse_memory, Dependency, DisciplineDecl, ProjectConfig};
use osprey_syntax::Flavor;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Find `.osp` and `.ospml` files beneath a directory in traversal order.
/// Unreadable directories and entries are skipped.
#[must_use]
pub fn native_source_files(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_native_sources(directory, &mut files);
    files
}

fn collect_native_sources(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_native_sources(&path, files);
        } else if source::is_native_source(&path) {
            files.push(path);
        }
    }
}

/// One source file selected for project assembly.
#[derive(Debug, Clone)]
pub struct SourceFile {
    /// Physical path, used only for reads and diagnostics.
    pub path: PathBuf,
    /// Flavor selected before parsing.
    pub flavor: Flavor,
    /// Original source text, retained for linking directives and diagnostics.
    pub source: String,
    /// Canonical parsed AST.
    pub program: osprey_ast::Program,
    /// The type discipline whose checker wrote this source, when it is an
    /// erased module rather than what the user wrote ([TYPES-DISCIPLINE-SEAM]).
    pub discipline: Option<Checked>,
}

/// What a discipline's checker said of the module it erased.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// The discipline's registered name.
    pub name: String,
    /// The module's guarded effects, keyed by path inside the namespace, each
    /// naming the discipline a handler's module must be checked by
    /// ([VERIFY-EFFECTS-ANYWHERE]).
    pub effect_disciplines: BTreeMap<String, String>,
}

impl std::ops::Deref for Checked {
    type Target = str;

    fn deref(&self) -> &str {
        &self.name
    }
}

/// A project-level failure tied to a source or manifest location when known.
/// Implements the source attribution required by [MODULES-DIAG].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectError {
    /// Human-readable diagnostic.
    pub message: String,
    /// Physical file involved, when applicable.
    pub path: Option<PathBuf>,
    /// One-based source line, when applicable.
    pub line: Option<usize>,
    /// Zero-based source column, when applicable.
    pub column: Option<usize>,
}

impl ProjectError {
    fn manifest(line: usize, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            path: None,
            line: Some(line),
            column: None,
        }
    }

    fn io(path: &Path, error: &std::io::Error) -> Self {
        Self {
            message: error.to_string(),
            path: Some(path.to_path_buf()),
            line: None,
            column: None,
        }
    }

    fn source(
        source: &SourceMetadata,
        position: Option<osprey_ast::Position>,
        message: impl Into<String>,
    ) -> Self {
        let local = position.and_then(|position| source.local_line(position.line));
        Self {
            message: message.into(),
            path: Some(source.path.clone()),
            line: local.and_then(|line| usize::try_from(line).ok()),
            column: position.and_then(|position| usize::try_from(position.column).ok()),
        }
    }
}

/// Source identity and global-line mapping retained after project flattening.
#[derive(Debug, Clone)]
pub struct SourceMetadata {
    /// Source index used by project diagnostics and [`AssembledProject::entry_source`].
    pub index: usize,
    /// Physical source path.
    pub path: PathBuf,
    /// Flavor selected for this file.
    pub flavor: Flavor,
    /// Original source text, retained for FFI link directives and tooling.
    pub source: String,
    /// First one-based line assigned to this source in the flattened position space.
    pub global_line_start: u32,
    /// Last one-based line assigned to this source in the flattened position space.
    pub global_line_end: u32,
    /// Set when the source is a discipline's erased module, so a type error
    /// in it is reported as that checker's fault, never as the user's.
    pub discipline: Option<Checked>,
}

impl SourceMetadata {
    /// Map a flattened global line back to this source's one-based local line.
    #[must_use]
    pub(crate) fn local_line(&self, global: u32) -> Option<u32> {
        (self.global_line_start..=self.global_line_end)
            .contains(&global)
            .then(|| {
                global
                    .saturating_sub(self.global_line_start)
                    .saturating_add(1)
            })
    }

    /// Map this source's one-based local line into the flattened position
    /// space: the inverse of [`Self::local_line`].
    #[must_use]
    pub fn global_line(&self, local: u32) -> u32 {
        local
            .saturating_add(self.global_line_start)
            .saturating_sub(1)
    }
}

/// One fully assembled project ready for the shared checker and backend.
#[derive(Debug, Clone)]
pub struct AssembledProject {
    /// Unconditional declaration and import requirements; namespace imports retain all providers.
    pub source_dependencies: Vec<SourceDependency>,
    /// Possible UFCS dependencies, requiring checked dispatch before inclusion.
    pub method_candidates: Vec<SourceDependency>,
    /// Non-fatal style and ownership advice from the resolved project graph.
    pub warnings: Vec<ProjectWarning>,
    /// Every state owner, in deterministic source-name order.
    pub state_boundaries: Vec<StateBoundary>,
    /// Flavor-neutral flat program with imports/modules removed and names resolved.
    pub program: osprey_ast::Program,
    /// The same program with every opaque alias expanded to its representation,
    /// which is what code generation lowers: the checker enforces the boundary
    /// on [`Self::program`], and past it an opaque alias IS its representation.
    /// `None` when the project declares none and one program serves both
    /// ([MODULES-OPAQUE-TYPES]).
    pub backend: Option<osprey_ast::Program>,
    /// Ordered executable statements contributed by the entry source.
    pub entry_prologue: Vec<osprey_ast::Stmt>,
    /// Index into [`Self::sources`] for the configured or inferred entry source.
    pub entry_source: usize,
    /// Source metadata and disjoint position ranges in deterministic path order.
    pub sources: Vec<SourceMetadata>,
    /// Source-level qualified name for each deterministic internal linkage name.
    pub source_name_by_mangled: BTreeMap<String, String>,
    /// Public source names after signature ascription and ancestor visibility.
    /// The value is true for an opaque type whose representation must stay hidden.
    /// Documentation consumes the same finalized surface as module resolution.
    pub public_api: BTreeMap<String, bool>,
    /// Resolved bindings removed by constant inlining, retained for API type inference.
    /// These declarations are metadata and must never be emitted as runtime initializers.
    pub documentation_bindings: Vec<osprey_ast::Stmt>,
}

impl AssembledProject {
    /// The program that editor and documentation queries check, including inlined source bindings.
    #[must_use]
    pub fn source_program(&self) -> std::borrow::Cow<'_, osprey_ast::Program> {
        let mut program = std::borrow::Cow::Borrowed(&self.program);
        if !self.documentation_bindings.is_empty() {
            program
                .to_mut()
                .statements
                .extend_from_slice(&self.documentation_bindings);
        }
        program
    }

    /// The program code generation lowers.
    #[must_use]
    pub fn backend_program(&self) -> &osprey_ast::Program {
        self.backend.as_ref().unwrap_or(&self.program)
    }

    /// Whether the function emitted as `symbol` is an exported module member:
    /// public, and owned by a module that is itself public. Its signature is
    /// API for every consumer of the module ([TYPE-ANNOTATION-REDUNDANT]).
    /// A namespace-level function is not a module member.
    #[must_use]
    pub fn exported_member(&self, symbol: &str) -> bool {
        let Some(name) = self.source_name_by_mangled.get(symbol) else {
            return false;
        };
        let owner = name.rsplit_once("::").map(|(owner, _)| owner);
        self.public_api.contains_key(name)
            && owner.is_some_and(|owner| self.public_api.contains_key(owner))
    }

    /// Metadata for the selected entry source, or `None` for a malformed value.
    #[must_use]
    pub fn entry(&self) -> Option<&SourceMetadata> {
        self.sources.get(self.entry_source)
    }

    /// Find the physical source and local line for a flattened position.
    #[must_use]
    pub fn source_at_line(&self, global: u32) -> Option<(&SourceMetadata, u32)> {
        self.sources
            .iter()
            .find_map(|source| source.local_line(global).map(|line| (source, line)))
    }
}

/// Read a directory project and parse every configured source file.
///
/// # Errors
///
/// Returns discovery, I/O, flavor-selection, and syntax diagnostics.
pub fn load(root: &Path) -> Result<(ProjectConfig, Vec<SourceFile>), Vec<ProjectError>> {
    load_selected(root, |_| true)
}

/// [`load`] restricted to the discovered sources `keep` accepts, so a caller
/// can assemble part of a project without parsing the rest.
///
/// # Errors
///
/// Returns discovery, I/O, flavor-selection, and syntax diagnostics.
pub fn load_selected(
    root: &Path,
    keep: impl Fn(&Path) -> bool,
) -> Result<(ProjectConfig, Vec<SourceFile>), Vec<ProjectError>> {
    let (config, mut paths) = discover(root)?;
    paths.retain(|path| keep(path));
    let sources = parse_sources(paths, &config)?;
    erase_disciplines(&config, sources).map(|sources| (config, sources))
}

/// Replace every non-`hm` source with the module its checker erased
/// ([TYPES-DISCIPLINE-SEAM]), building checkers under the project's cache.
fn erase_disciplines(
    config: &ProjectConfig,
    sources: Vec<SourceFile>,
) -> Result<Vec<SourceFile>, Vec<ProjectError>> {
    let runner = discipline::ProcessRunner::new(
        compiler_binary(),
        paths::discipline_cache(&config.directory).join("build"),
    );
    discipline::apply(config, sources, &runner)
}

/// The compiler a checker package is built with: `OSPREY_BIN` when set (the
/// corpus harness points it at another build), else this executable.
pub(crate) fn compiler_binary() -> PathBuf {
    std::env::var_os("OSPREY_BIN")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| PathBuf::from("osprey"))
}

/// Discover the current manifest and source membership without parsing files.
/// Editors reuse this CLI discovery contract while caching unchanged syntax.
///
/// # Errors
/// Returns manifest and source-root discovery failures.
pub fn discover(root: &Path) -> Result<(ProjectConfig, Vec<PathBuf>), Vec<ProjectError>> {
    let text = read_manifest(&root.join("osprey.toml"))?;
    discover_manifest(root, text.as_deref())
}

/// The configuration of the project at `root`, or `None` when its manifest or
/// source roots cannot be read.
#[must_use]
pub fn manifest_config(root: &Path) -> Option<ProjectConfig> {
    discover(root).ok().map(|(config, _)| config)
}

/// Whether the project at `root` lists `file` among its sources; `None` when
/// the project cannot be read at all.
#[must_use]
pub fn lists_source(root: &Path, file: &Path) -> Option<bool> {
    manifest_config(root).map(|config| config.contains_source(root, file))
}

/// Discover a project from in-memory `manifest` text (an editor's unsaved
/// `osprey.toml` buffer) instead of reading the manifest from disk.
///
/// # Errors
/// Returns manifest and source-root discovery failures.
pub fn discover_manifest(
    root: &Path,
    manifest: Option<&str>,
) -> Result<(ProjectConfig, Vec<PathBuf>), Vec<ProjectError>> {
    let manifest_path = root.join("osprey.toml");
    let mut config = match manifest {
        Some(text) => parse_config(text, &manifest_path)?,
        None => ProjectConfig::for_root(root),
    };
    workspace::adopt(root, &mut config)?;
    let found = source::discover_with_manifest(&paths::plain(root), &config, manifest)
        .map_err(|error| vec![error])?;
    Ok((config, found))
}

/// Assemble already-loaded sources into one resolved canonical program.
///
/// # Errors
///
/// Returns all project graph, import, signature, entry, and state diagnostics.
pub fn assemble(
    config: &ProjectConfig,
    sources: &[SourceFile],
) -> Result<AssembledProject, Vec<ProjectError>> {
    assemble::assemble(config, sources)
}

/// [`assemble`] after the discipline seam, as the CLI builds: a disciplined
/// module is assembled as its checker's erased module, so the editor never
/// reads proof syntax as Osprey statements.
///
/// # Errors
///
/// Returns discipline-checker diagnostics, then everything [`assemble`] does.
pub fn assemble_erased(
    config: &ProjectConfig,
    sources: &[SourceFile],
) -> Result<AssembledProject, Vec<ProjectError>> {
    if !discipline::any_disciplined(config, sources) {
        return assemble(config, sources);
    }
    erase_disciplines(config, sources.to_vec()).and_then(|erased| assemble(config, &erased))
}

/// Module-bearing single files need resolver/flattening; ordinary scripts must
/// bypass it so their existing IR and debugger symbol names remain exact. A
/// script declaring a type alias (`type Score = int`) needs it too: the
/// resolver is what expands an alias into its representation, and a script
/// that skipped it kept `Score` as a nominal type nothing could unify with.
#[must_use]
pub fn needs_assembly(program: &osprey_ast::Program) -> bool {
    use osprey_ast::Stmt;
    program.statements.iter().any(|statement| {
        matches!(
            statement,
            Stmt::Namespace { .. }
                | Stmt::Module { .. }
                | Stmt::Import(_)
                | Stmt::Signature { .. }
                | Stmt::Type { alias: Some(_), .. }
        )
    })
}

/// Assemble one module-aware source in isolation, without sweeping up sibling
/// files — the single-file path shared by the CLI and the language server.
///
/// # Errors
///
/// Returns all project graph, import, signature, entry, and state diagnostics.
pub fn assemble_one(source_file: SourceFile) -> Result<AssembledProject, Vec<ProjectError>> {
    let root = source_file
        .path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let config = ProjectConfig::for_root(&root);
    assemble(&config, &[source_file])
}

/// Load and assemble a directory project in one operation.
///
/// # Errors
///
/// Returns all loading, parsing, and project-assembly diagnostics.
pub fn load_and_assemble(root: &Path) -> Result<AssembledProject, Vec<ProjectError>> {
    let (config, sources) = load(root)?;
    assemble(&config, &sources)
}

fn read_manifest(manifest_path: &Path) -> Result<Option<String>, Vec<ProjectError>> {
    manifest_path
        .is_file()
        .then(|| std::fs::read_to_string(manifest_path))
        .transpose()
        .map_err(|error| vec![ProjectError::io(manifest_path, &error)])
}

fn load_config(root: &Path, manifest_path: &Path) -> Result<ProjectConfig, Vec<ProjectError>> {
    let Some(text) = read_manifest(manifest_path)? else {
        return Ok(ProjectConfig::for_root(root));
    };
    parse_config(&text, manifest_path)
}

fn parse_config(text: &str, manifest_path: &Path) -> Result<ProjectConfig, Vec<ProjectError>> {
    ProjectConfig::parse(text, manifest_path).map_err(|mut errors| {
        for error in &mut errors {
            error.path = Some(manifest_path.to_path_buf());
        }
        errors
    })
}

fn parse_sources(
    paths: Vec<PathBuf>,
    config: &ProjectConfig,
) -> Result<Vec<SourceFile>, Vec<ProjectError>> {
    let mut errors = Vec::new();
    let texts = paths
        .into_iter()
        .filter_map(|path| {
            if math::is_math(&path) {
                return Some((path, String::new()));
            }
            match std::fs::read_to_string(&path) {
                Ok(text) => Some((path, text)),
                Err(error) => {
                    errors.push(ProjectError::io(&path, &error));
                    None
                }
            }
        })
        .collect();
    let (results, parse_errors) = parse_loaded(texts, config);
    errors.extend(parse_errors);
    if errors.is_empty() {
        Ok(results.into_iter().flatten().collect())
    } else {
        Err(errors)
    }
}

/// Parse a project's sources from the given texts (an editor's live
/// buffers), exactly as a load parses them from disk: every Dart source in one
/// batch, so each library sees its package siblings ([LSP-WORKSPACE]). Each
/// result pairs with its input, holding that file's own errors.
#[must_use]
pub fn parse_texts(
    texts: Vec<(PathBuf, String)>,
    config: &ProjectConfig,
) -> Vec<Result<SourceFile, Vec<ProjectError>>> {
    let paths: Vec<PathBuf> = texts.iter().map(|(path, _)| path.clone()).collect();
    let (results, errors) = parse_loaded(texts, config);
    let errors_of = |path: Option<&Path>| -> Vec<ProjectError> {
        errors
            .iter()
            .filter(|error| match path {
                Some(path) => error.path.as_deref() == Some(path),
                None => error
                    .path
                    .as_ref()
                    .is_none_or(|owner| !paths.contains(owner)),
            })
            .cloned()
            .collect()
    };
    paths
        .iter()
        .zip(results)
        .map(|(path, result)| {
            let own = errors_of(Some(path));
            match result {
                Some(file) if own.is_empty() => Ok(file),
                // Nothing of its own: the batch failed as a whole.
                None if own.is_empty() => Err(errors_of(None)),
                _ => Err(own),
            }
        })
        .collect()
}

/// Every `(path, text)` parsed by its flavor, Dart sources as one batch; a
/// math source is read from its path.
fn parse_loaded(
    texts: Vec<(PathBuf, String)>,
    config: &ProjectConfig,
) -> (Vec<Option<SourceFile>>, Vec<ProjectError>) {
    let configured = config.flavor;
    let types = config.types.as_deref();
    let mut dart_entries: Vec<(usize, PathBuf, String)> = Vec::new();
    let mut results: Vec<Option<SourceFile>> = vec![None; texts.len()];
    let mut errors = Vec::new();
    for (idx, (path, source)) in texts.into_iter().enumerate() {
        if math::is_math(&path) {
            match parse_source(path, configured, types) {
                Ok(source) => {
                    if let Some(slot) = results.get_mut(idx) {
                        *slot = Some(source);
                    }
                }
                Err(mut source_errors) => errors.append(&mut source_errors),
            }
            continue;
        }
        let label = path.to_string_lossy();
        match osprey_syntax::resolve_flavor(configured, &label, &source) {
            Ok(Flavor::Dart) => dart_entries.push((idx, path, source)),
            Ok(_) => match parse_text_in(path, source, configured, types) {
                Ok(parsed) => {
                    if let Some(slot) = results.get_mut(idx) {
                        *slot = Some(parsed);
                    }
                }
                Err(mut source_errors) => errors.append(&mut source_errors),
            },
            Err(message) => errors.push(ProjectError {
                message,
                path: Some(path),
                line: None,
                column: None,
            }),
        }
    }
    dart_packages::parse_batch(dart_entries, config, &mut results, &mut errors);
    (results, errors)
}

fn parse_source(
    path: PathBuf,
    configured: Option<Flavor>,
    types: Option<&str>,
) -> Result<SourceFile, Vec<ProjectError>> {
    let source =
        std::fs::read_to_string(&path).map_err(|error| vec![ProjectError::io(&path, &error)])?;
    parse_text_in(path, source, configured, types)
}

/// Parse disk or unsaved text using the project's flavor configuration. A
/// `.lean` math source yields the module generated from it ([MATH-CODE-SOURCES]).
///
/// # Errors
/// Returns flavor-selection and syntax errors with physical source locations.
pub fn parse_text(
    path: PathBuf,
    source: String,
    configured: Option<Flavor>,
) -> Result<SourceFile, Vec<ProjectError>> {
    parse_text_in(path, source, configured, None)
}

/// [`parse_text`] for a project whose `[project].types` is `types`. A source
/// checked by a discipline other than `hm` belongs to that discipline's
/// checker, whose theory may use syntax the HM frontend rejects
/// ([PROOF-SOURCE-DISCIPLINE]); its HM syntax errors are not this frontend's
/// to report. The error-recovered tree is kept only as the outline the seam
/// reads (namespaces, modules, imports), and the seam replaces the whole
/// source with the checker's erased module, which must parse strictly
/// ([TYPES-DISCIPLINE-SEAM]).
fn parse_text_in(
    path: PathBuf,
    source: String,
    configured: Option<Flavor>,
    types: Option<&str>,
) -> Result<SourceFile, Vec<ProjectError>> {
    if math::is_math(&path) {
        return math::parse(&path, &source);
    }
    let label = path.to_string_lossy();
    let flavor = osprey_syntax::resolve_flavor(configured, &label, &source).map_err(|message| {
        vec![ProjectError {
            message,
            path: Some(path.clone()),
            line: None,
            column: None,
        }]
    })?;
    let parsed = osprey_syntax::parse_program_with_flavor(&source, flavor);
    let outline_only = discipline::marker(&source)
        .or(types)
        .unwrap_or(discipline::HM)
        != discipline::HM;
    if !parsed.errors.is_empty() && !outline_only {
        return Err(parsed
            .errors
            .into_iter()
            .map(|error| ProjectError {
                message: error.message,
                path: Some(path.clone()),
                line: usize::try_from(error.position.line).ok(),
                column: usize::try_from(error.position.column).ok(),
            })
            .collect());
    }
    Ok(SourceFile {
        path,
        flavor,
        source,
        program: parsed.program,
        discipline: None,
    })
}
