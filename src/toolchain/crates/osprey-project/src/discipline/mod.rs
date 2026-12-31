//! The type-discipline seam of spec 0050 ([TYPES-DISCIPLINE-SEAM]).
//!
//! A source marked `// osprey: types=<name>` is handed to the checker package
//! registered under `<name>` before project assembly. The checker answers with
//! an export signature and an erased module; the erased module is parsed by
//! the ordinary frontend, ascribed to that signature and then flows through
//! assembly, `check_program` and codegen exactly as an `hm` source does.
//! Nothing below this module knows a discipline's name.

mod cache;
mod erase;
mod facts;
mod imports;
mod inputs;
mod mentions;
pub mod protocol;
mod protocol_model;
mod prune;
mod registry;
mod render;
mod runner;
mod signature_effects;
mod signed;
#[cfg(test)]
mod tests;
mod tree;
mod unread;

pub use imports::export_signature;
pub(crate) use registry::{locate, LockDigests, INSTALL_ROOT};
pub use registry::{Discipline, Registry};
pub(crate) use runner::{CheckerRunner, ProcessRunner};
pub use unread::unread_contracts;

use crate::{ProjectConfig, ProjectError, SourceFile};
use std::path::Path;

pub use osprey_syntax::{discipline_marker as marker, HM_DISCIPLINE as HM};

/// Every failure of the seam itself is one diagnostic kind, so a wrong checker
/// is never reported as a type error in the user's module.
pub const ERROR_PREFIX: &str = "discipline-error";

/// The discipline a source is checked by: file marker, then
/// `[project].types`, then `hm`. Implements [TYPES-DISCIPLINE-SELECT].
#[must_use]
pub fn select<'a>(config: &'a ProjectConfig, source: &'a str) -> &'a str {
    marker(source).or(config.types.as_deref()).unwrap_or(HM)
}

/// Whether any source of the project needs a checker process at all. A
/// project with no marker and no `[project].types` never reads the registry,
/// builds a checker or links anything new ([TYPES-DISCIPLINE-NO-HARM]).
#[must_use]
pub(crate) fn any_disciplined(config: &ProjectConfig, sources: &[SourceFile]) -> bool {
    sources
        .iter()
        .any(|source| select(config, &source.source) != HM)
}

/// Run every non-`hm` source through its discipline and return the sources
/// the assembler sees: `hm` sources unchanged, the others replaced by their
/// erased modules under the signatures their checkers wrote. Sources are
/// visited in dependency order so each request carries the export
/// signatures of what it imports ([TYPES-DISCIPLINE-PROTOCOL]).
///
/// # Errors
/// Every `discipline-error` of [TYPES-DISCIPLINE-VERIFICATION]: unknown or
/// duplicate name, checker build or crash, timeout, malformed response,
/// unparsable erased module, module without a signature, or an imported
/// `hm` module whose signature could not be inferred.
pub(crate) fn apply(
    config: &ProjectConfig,
    sources: Vec<SourceFile>,
    runner: &dyn CheckerRunner,
) -> Result<Vec<SourceFile>, Vec<ProjectError>> {
    if !any_disciplined(config, &sources) {
        return Ok(sources);
    }
    let registry = Registry::discover(config).map_err(|error| vec![error])?;
    apply_with(config, sources, runner, &registry)
}

/// [`apply`] against an already discovered registry.
///
/// # Errors
/// As [`apply`].
pub(crate) fn apply_with(
    config: &ProjectConfig,
    sources: Vec<SourceFile>,
    runner: &dyn CheckerRunner,
    registry: &Registry,
) -> Result<Vec<SourceFile>, Vec<ProjectError>> {
    let order = imports::order(config, &sources);
    let needed = imports::needed(config, &sources);
    let env = Env {
        config,
        registry,
        runner,
    };
    let mut state = SeamState::new(sources);
    for index in order {
        let Some(source) = state.slots.get_mut(index).and_then(Option::take) else {
            continue;
        };
        state
            .visits
            .push(facts::Visit::new(config, &source, &state.exports));
        if let Err(error) = step_source(&env, source, needed.contains(&index), &mut state) {
            return Err(vec![error]);
        }
    }
    if let Err(error) = flush_deferred(config, &mut state, true) {
        return Err(vec![error]);
    }
    facts::every_caller(config, registry, runner, &state.visits, &state.exports)?;
    Ok(state.visited)
}

struct Env<'a> {
    config: &'a ProjectConfig,
    registry: &'a Registry,
    runner: &'a dyn CheckerRunner,
}

struct SeamState {
    exports: imports::Exports,
    visited: Vec<SourceFile>,
    deferred: Vec<PendingSigned>,
    visits: Vec<facts::Visit>,
    slots: Vec<Option<SourceFile>>,
}

impl SeamState {
    fn new(sources: Vec<SourceFile>) -> Self {
        let count = sources.len();
        Self {
            exports: imports::Exports::default(),
            visited: Vec::with_capacity(count),
            deferred: Vec::new(),
            visits: Vec::with_capacity(count),
            slots: sources.into_iter().map(Some).collect(),
        }
    }
}

struct PendingSigned {
    source: SourceFile,
    erased: SourceFile,
    discipline: Discipline,
    response: protocol::Response,
}

fn step_source(
    env: &Env<'_>,
    source: SourceFile,
    wanted: bool,
    state: &mut SeamState,
) -> Result<(), ProjectError> {
    let name = select(env.config, &source.source).to_owned();
    if name == HM {
        if wanted {
            state
                .exports
                .record_hm(env.config, &source, &state.visited)?;
        }
        state.visited.push(source);
    } else {
        check_disciplined(env, &source, &name, state)?;
    }
    flush_deferred(env.config, state, false)
}

fn check_disciplined(
    env: &Env<'_>,
    source: &SourceFile,
    name: &str,
    state: &mut SeamState,
) -> Result<(), ProjectError> {
    let (discipline, response) = run_checker(env, source, name, &state.exports)?;
    if let Some(pending) = maybe_defer(env.config, source, discipline, &response, &state.slots)? {
        state.deferred.push(pending);
        return Ok(());
    }
    let checked = finish_visited(env.config, source, discipline, response, state)?;
    state.visited.push(checked);
    Ok(())
}

fn finish_visited(
    config: &ProjectConfig,
    source: &SourceFile,
    discipline: &Discipline,
    response: protocol::Response,
    state: &mut SeamState,
) -> Result<SourceFile, ProjectError> {
    finalize_checked(
        config,
        source,
        &state.visited,
        discipline,
        response,
        &mut state.exports,
    )
}

fn run_checker<'a>(
    env: &'a Env<'a>,
    source: &SourceFile,
    name: &str,
    exports: &imports::Exports,
) -> Result<(&'a Discipline, protocol::Response), ProjectError> {
    let discipline = env
        .registry
        .get(name)
        .ok_or_else(|| unknown(&source.path, name, &source.source))?;
    let request =
        protocol::Request::new(source, env.config, exports.for_source(env.config, source));
    let response = cache::run_cached(env.config, discipline, env.runner, &request)
        .map_err(|msg| failure(&source.path, discipline, &msg))?;
    Ok((discipline, response))
}

fn maybe_defer(
    config: &ProjectConfig,
    source: &SourceFile,
    discipline: &Discipline,
    response: &protocol::Response,
    slots: &[Option<SourceFile>],
) -> Result<Option<PendingSigned>, ProjectError> {
    let unsigned = response.accepted() && response.signature.is_empty();
    let Some(erased) = response.erased.clone().filter(|_| unsigned) else {
        return Ok(None);
    };
    let parsed = erase::erased_file(source, discipline, erased).map_err(|e| unparsed(source, e))?;
    if !mentions::has_unvisited_sibling(config, &parsed, slots) {
        return Ok(None);
    }
    Ok(Some(PendingSigned::new(
        source, parsed, discipline, response,
    )))
}

impl PendingSigned {
    fn new(
        source: &SourceFile,
        erased: SourceFile,
        discipline: &Discipline,
        response: &protocol::Response,
    ) -> Self {
        Self {
            source: source.clone(),
            erased,
            discipline: discipline.clone(),
            response: response.clone(),
        }
    }
}

fn finalize_checked(
    config: &ProjectConfig,
    source: &SourceFile,
    visited: &[SourceFile],
    discipline: &Discipline,
    response: protocol::Response,
    exports: &mut imports::Exports,
) -> Result<SourceFile, ProjectError> {
    let compiler_signed = response.accepted() && response.signature.is_empty();
    let response = signed::signed(config, source, visited, discipline, response)?;
    facts::signed(&response, source, discipline)?;
    let (signature, promised) = (response.signature.clone(), response.facts.clone());
    let erased = erase::erased_source(source, discipline, response, compiler_signed)
        .map_err(|error| unparsed(source, error))?;
    exports.record_checked(&erased, &discipline.name, &signature, &promised);
    Ok(erased)
}

fn flush_deferred(
    config: &ProjectConfig,
    state: &mut SeamState,
    force: bool,
) -> Result<(), ProjectError> {
    let mut index = 0;
    while let Some(pending) = state.deferred.get(index) {
        if !force && mentions::has_unvisited_sibling(config, &pending.erased, &state.slots) {
            index += 1;
            continue;
        }
        let pending = state.deferred.remove(index);
        sign_pending(config, pending, state)?;
    }
    Ok(())
}

fn sign_pending(
    config: &ProjectConfig,
    p: PendingSigned,
    state: &mut SeamState,
) -> Result<(), ProjectError> {
    let mut pool = state.visited.clone();
    pool.extend(state.deferred.iter().map(|d| d.erased.clone()));
    let checked = finalize_checked(
        config,
        &p.source,
        &pool,
        &p.discipline,
        p.response,
        &mut state.exports,
    )?;
    state.visited.push(checked);
    Ok(())
}

/// A checker that refuses a module without saying where, when the module does
/// not parse, is answered by the syntax error first: its line, its column and
/// its remedy, then everything the checker said (#698).
fn unparsed(source: &SourceFile, error: ProjectError) -> ProjectError {
    if error.line.is_some() {
        return error;
    }
    match protocol::Ast::parse(&source.source, source.flavor) {
        Ok(_) => error,
        Err(syntax) => ProjectError {
            message: format!("{}\n{}", syntax.message, error.message),
            line: usize::try_from(syntax.position.line).ok(),
            column: usize::try_from(syntax.position.column).ok(),
            ..error
        },
    }
}

fn unknown(path: &Path, name: &str, source: &str) -> ProjectError {
    let message = format!(
        "{ERROR_PREFIX}: no dependency registers the type discipline `{name}`; \
         add the package that declares `[discipline] name = \"{name}\"` under [dependencies]"
    );
    at_marker(path, source, message)
}

/// The errors of a file outside every project that promises a guarantee. No
/// manifest says which package checks the discipline its header names, so
/// nothing may call it checked ([TYPES-DISCIPLINE-SELECT-LONE]).
#[must_use]
pub fn unchecked(path: &Path, source: &str) -> Vec<ProjectError> {
    match marker(source) {
        None | Some(HM) => Vec::new(),
        Some(name) => vec![no_checker(path, source, name)],
    }
}

fn no_checker(path: &Path, source: &str, name: &str) -> ProjectError {
    let message = if name.is_empty() {
        "The `types=` header names no type discipline. Write a name after it, such as \
         `types=bounded`, or remove the header."
            .to_owned()
    } else {
        format!(
            "Nothing checks the `{name}` guarantees in this file, because it is not part of a \
             project. Add an `osprey.toml` that lists the package providing `{name}` under \
             [dependencies], and check the project."
        )
    };
    at_marker(path, source, message)
}

fn at_marker(path: &Path, source: &str, message: String) -> ProjectError {
    let line = source
        .lines()
        .position(|line| marker(line).is_some())
        .map(|index| index + 1);
    ProjectError {
        message,
        path: Some(path.to_path_buf()),
        line,
        column: None,
    }
}

pub(crate) fn failure(path: &Path, discipline: &Discipline, message: &str) -> ProjectError {
    ProjectError {
        message: format!(
            "{ERROR_PREFIX}: checker `{}` of discipline `{}` {message}",
            discipline.package, discipline.name
        ),
        path: Some(path.to_path_buf()),
        line: None,
        column: None,
    }
}
