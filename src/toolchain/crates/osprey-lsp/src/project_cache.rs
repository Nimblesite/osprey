//! One project analysis, shared by the open files that answer the same edit.
//! Implements [LSP-PROJECT-BATCH].

use crate::memberships::{affected, Manifests};
use lspkit::vfs::DocumentUri;
use osprey_project::{AssembledProject, ProjectConfig, ProjectError, SourceFile};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

pub(crate) mod proof;
pub(crate) use proof::Prove;

/// Everything that decides the answer: the manifest settings and the text of
/// every file the project assembles. Compared exactly — a digest would let two
/// different projects collide and hand a reader another project's errors.
#[derive(Debug)]
struct Inputs {
    config: ProjectConfig,
    sources: Vec<Arc<SourceFile>>,
}

impl Inputs {
    fn of(config: &ProjectConfig, sources: &[Arc<SourceFile>]) -> Self {
        Self {
            config: config.clone(),
            sources: sources.to_vec(),
        }
    }

    fn are(&self, config: &ProjectConfig, sources: &[Arc<SourceFile>]) -> bool {
        self.config == *config
            && self.sources.len() == sources.len()
            && self.sources.iter().zip(sources).all(|(old, new)| {
                Arc::ptr_eq(old, new)
                    || (&old.path, old.flavor, &old.source) == (&new.path, new.flavor, &new.source)
            })
    }
}

/// One project's assembly, type errors and warnings, shared by every open file
/// of that project. Each open sibling asks for its own diagnostics after every
/// keystroke, and each answer needs the whole project assembled and checked:
/// without this, N open files cost N of those per edit.
/// The key is the whole input, so an edit to any buffer — or to the manifest —
/// misses and recomputes. The reuse is between siblings answering the SAME
/// edit; unchanged inputs can also be reused on later requests.
#[derive(Debug)]
pub(crate) struct Checked {
    pub(crate) assembled: Result<AssembledProject, Vec<ProjectError>>,
    pub(crate) errors: Vec<osprey_types::TypeError>,
    /// The advice that needs no proof ([LSP-PROOF-IDLE]).
    warnings: crate::warning_actions::Warnings,
    /// The solve a later proof starts from; `None` for a program with errors.
    program: Option<osprey_types::CheckedProgram>,
    /// The finished proof of each open file.
    proofs: Mutex<std::collections::BTreeMap<PathBuf, Arc<[osprey_types::RedundantAnnotation]>>>,
    callbacks: std::sync::OnceLock<Arc<[osprey_types::TypeWarning]>>,
    /// The assembled program's types and where it declares each function,
    /// inferred when an editor view first asks ([LSP-HOVER-PROJECT]).
    typed: std::sync::OnceLock<(Arc<osprey_types::ProgramTypes>, crate::inferred::Functions)>,
    /// Top-level declaration count before trimming the duplicate assembled AST.
    declarations: usize,
    /// Function declaration positions collected before trimming the assembled AST.
    functions: Option<crate::inferred::Functions>,
}

/// An assembled program's types and where it declares each function.
pub(crate) fn typed(
    project: &AssembledProject,
) -> (Arc<osprey_types::ProgramTypes>, crate::inferred::Functions) {
    (
        Arc::new(osprey_types::infer_program(&project.source_program())),
        declared_functions(&project.program),
    )
}

fn declared_functions(program: &osprey_ast::Program) -> crate::inferred::Functions {
    let mut declared = Declared::default();
    osprey_ast::walk_program(program, &mut declared);
    Arc::new(declared.0)
}

/// Collects where an assembled program declares each function.
#[derive(Default)]
struct Declared(std::collections::BTreeMap<(u32, u32), String>);

impl osprey_ast::AstVisitor for Declared {
    fn statement(&mut self, statement: &osprey_ast::Stmt) {
        if let osprey_ast::Stmt::Function {
            name,
            position: Some(at),
            ..
        } = statement
        {
            drop(self.0.insert((at.line, at.column), name.clone()));
        }
    }
}

impl Checked {
    /// The project's answers for the source file at `path`; `None` when the
    /// project does not assemble or does not contain it.
    pub(crate) fn inferred(&self, path: &std::path::Path) -> Option<crate::inferred::Inferred> {
        let project = self.assembled.as_ref().ok()?;
        let source = project
            .sources
            .iter()
            .find(|source| crate::workspace::same_path(&source.path, path))?;
        let (types, functions) = self.typed.get_or_init(|| self.typed_project(project));
        Some(crate::inferred::Inferred::placed(
            Arc::clone(types),
            Arc::clone(functions),
            source.global_line(1).saturating_sub(1),
        ))
    }

    fn typed_project(
        &self,
        project: &AssembledProject,
    ) -> (Arc<osprey_types::ProgramTypes>, crate::inferred::Functions) {
        let functions = self
            .functions
            .clone()
            .unwrap_or_else(|| declared_functions(&project.program));
        let reused = project
            .documentation_bindings
            .is_empty()
            .then_some(self.program.as_ref())
            .flatten()
            .and_then(osprey_types::CheckedProgram::source_types_arc);
        let types = reused
            .unwrap_or_else(|| Arc::new(osprey_types::infer_program(&project.source_program())));
        (types, functions)
    }
}

/// The latest analysis of one project root, locked on its own.
type Slot = Arc<Mutex<Option<(Inputs, Arc<Checked>)>>>;

/// How many closed projects keep their check while others are checked.
const CHECKED_PROJECTS: usize = 2;

/// Each engine owns its memo: unrelated servers and parallel tests cannot
/// evict the project while its open siblings are being refreshed.
#[derive(Debug, Default)]
pub(crate) struct ProjectCache {
    latest: Mutex<std::collections::BTreeMap<PathBuf, Slot>>,
    sources: Mutex<crate::project_sources::SourceCache>,
    #[cfg(test)]
    computed: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    looked_up: std::sync::atomic::AtomicUsize,
}

impl ProjectCache {
    pub(crate) fn checked(
        &self,
        root: &std::path::Path,
        config: &ProjectConfig,
        sources: &[Arc<SourceFile>],
    ) -> Arc<Checked> {
        let slot = self.slot(root);
        // The entry is replaced whole, so a poisoned mutex cannot expose a
        // partially written analysis. One lock per project, held through the
        // computation: siblings asking together share one analysis, while a
        // request in another project never waits for it.
        let mut latest = lock(&slot);
        if let Some((_, value)) = latest
            .as_ref()
            .filter(|(seen, _)| seen.are(config, sources))
        {
            return Arc::clone(value);
        }
        // Two analyses of a large project at once doubled the peak (#1030).
        *latest = None;
        let value = Arc::new(analyse(config, sources));
        #[cfg(test)]
        let _ = self
            .computed
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *latest = Some((Inputs::of(config, sources), Arc::clone(&value)));
        value
    }

    /// Once nothing is left to check, only the projects of open documents keep
    /// their check [LSP-MEMORY-RETENTION]. An idle server kept five (#1030).
    pub(crate) fn rest(&self) {
        let kept = lock(&self.sources).kept(0);
        lock(&self.latest).retain(|root, _| kept.contains(root));
    }

    /// The slot of the project at `root`, dropping those nothing keeps.
    fn slot(&self, root: &std::path::Path) -> Slot {
        let kept = lock(&self.sources).kept(CHECKED_PROJECTS);
        let mut slots = lock(&self.latest);
        slots.retain(|known, _| known == root || kept.contains(known));
        Arc::clone(slots.entry(root.to_path_buf()).or_default())
    }

    pub(crate) fn sources(
        &self,
        uri: &str,
        vfs: Option<&lspkit::vfs::Vfs>,
        text: Option<&str>,
    ) -> Option<Result<crate::project_sources::Sources, Vec<ProjectError>>> {
        lock(&self.sources).load(uri, vfs, text)
    }

    pub(crate) fn view(&self, uri: &str, vfs: &lspkit::vfs::Vfs) -> crate::workspace::View {
        self.sources(uri, Some(vfs), None)
            .and_then(Result::ok)
            .map_or_else(crate::workspace::View::default, |sources| sources.view(uri))
    }

    /// [`Self::view`] with every project that includes the document, for the
    /// features that list the uses of a name ([LSP-WORKSPACE]).
    pub(crate) fn users_view(&self, uri: &str, vfs: &lspkit::vfs::Vfs) -> crate::workspace::View {
        lock(&self.sources)
            .load_with_users(uri, vfs)
            .and_then(Result::ok)
            .map_or_else(crate::workspace::View::default, |sources| sources.view(uri))
    }

    /// [`Self::view`] with the project's checked types, for the features that
    /// display one ([LSP-HOVER-PROJECT]).
    pub(crate) fn typed_view(&self, uri: &str, vfs: &lspkit::vfs::Vfs) -> crate::workspace::View {
        self.view_for_buffer(uri, vfs, None)
    }

    /// Completion uses the parser's recovered declarations while the user is typing.
    pub(crate) fn view_for_buffer(
        &self,
        uri: &str,
        vfs: &lspkit::vfs::Vfs,
        buffer: Option<&str>,
    ) -> crate::workspace::View {
        let Some(Ok(mut sources)) = self.sources(uri, Some(vfs), buffer) else {
            return crate::workspace::View::default();
        };
        if let Some(text) = buffer.filter(|_| sources.incomplete || !sources.errors.is_empty()) {
            sources.recover_current(uri, text);
        }
        let mut view = sources.view(uri);
        if view.current.is_some() {
            view.checked = Some(self.checked(&sources.root, &sources.config, &sources.files));
        }
        view
    }

    pub(crate) fn opened(&self, uri: &str, open: bool) {
        lock(&self.sources).opened(uri, open);
    }

    pub(crate) fn documents(&self) -> Vec<DocumentUri> {
        lock(&self.sources).documents()
    }

    /// The `documents` a change to any of `changed` can alter. The disk is
    /// searched after the cache's lock is released.
    pub(crate) fn affected(
        &self,
        documents: Vec<DocumentUri>,
        changed: &[DocumentUri],
    ) -> Vec<DocumentUri> {
        let projects = lock(&self.sources).projects();
        let mut manifests = Manifests::default();
        let affected = affected(&projects, &mut manifests, documents, changed);
        #[cfg(test)]
        let _ = self
            .looked_up
            .fetch_add(manifests.searched(), std::sync::atomic::Ordering::Relaxed);
        affected
    }

    /// How many folders were searched for their manifest to place changes.
    #[cfg(test)]
    pub(crate) fn lookups(&self) -> usize {
        self.looked_up.load(std::sync::atomic::Ordering::Relaxed)
    }

    #[cfg(test)]
    pub(crate) fn parses(&self) -> usize {
        lock(&self.sources).parses
    }

    /// How many project analyses and parsed files the cache holds.
    #[cfg(test)]
    pub(crate) fn retained(&self) -> (usize, usize) {
        (lock(&self.latest).len(), lock(&self.sources).retained())
    }

    #[cfg(test)]
    pub(crate) fn analyses(&self) -> usize {
        self.computed.load(std::sync::atomic::Ordering::Relaxed)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(error) => PoisonError::into_inner(error),
    }
}

fn analyse(config: &ProjectConfig, sources: &[Arc<SourceFile>]) -> Checked {
    let mut assembled = osprey_project::assemble_erased(config, sources);
    let (mut program, errors) = match assembled
        .as_ref()
        .map(|project| osprey_types::check_and_publish(&project.program))
    {
        Ok(Ok(program)) => (Some(program), Vec::new()),
        Ok(Err(errors)) => (None, errors),
        Err(_) => (None, Vec::new()),
    };
    let warnings = unproved(assembled.as_ref().ok(), program.as_ref());
    if let Some(program) = &mut program {
        program.discard_codegen();
    }
    let trimmed = trim_assembled(assembled.as_mut().ok(), program.is_some());
    checked_entry(assembled, errors, warnings, program, trimmed)
}

fn checked_entry(
    assembled: Result<AssembledProject, Vec<ProjectError>>,
    errors: Vec<osprey_types::TypeError>,
    warnings: crate::warning_actions::Warnings,
    program: Option<osprey_types::CheckedProgram>,
    (declarations, functions): (usize, Option<crate::inferred::Functions>),
) -> Checked {
    Checked {
        assembled,
        errors,
        warnings,
        program,
        proofs: Mutex::default(),
        callbacks: std::sync::OnceLock::new(),
        typed: std::sync::OnceLock::new(),
        declarations,
        functions,
    }
}

/// Drop codegen-only ASTs and, when `CheckedProgram` owns the checked source,
/// the duplicate assembled AST after keeping declaration counts and positions
/// (#1030).
fn trim_assembled(
    project: Option<&mut AssembledProject>,
    has_checked: bool,
) -> (usize, Option<crate::inferred::Functions>) {
    let Some(project) = project else {
        return (0, None);
    };
    let declarations = project.program.statements.len();
    clear_codegen_fields(project);
    let functions = (has_checked && project.documentation_bindings.is_empty()).then(|| {
        let functions = declared_functions(&project.program);
        project.program.statements = Vec::new();
        functions
    });
    (declarations, functions)
}

fn clear_codegen_fields(project: &mut AssembledProject) {
    project.backend = None;
    project.entry_prologue = Vec::new();
    project.method_candidates = Vec::new();
    project.source_dependencies = Vec::new();
    project.state_boundaries = Vec::new();
}

/// The advice on a program that checks, without the redundancy proof.
fn unproved(
    project: Option<&AssembledProject>,
    program: Option<&osprey_types::CheckedProgram>,
) -> crate::warning_actions::Warnings {
    let advice = project.zip(program).map(|(project, program)| {
        let exported = |symbol: &str| project.exported_member(symbol);
        crate::warning_actions::Warnings::unproved(program, &exported)
    });
    advice.unwrap_or_default()
}

#[cfg(test)]
mod tests;
