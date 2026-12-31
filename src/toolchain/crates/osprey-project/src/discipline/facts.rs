//! Promises a discipline makes about a module's exports, held for every
//! caller ([TYPES-DISCIPLINE-FACTS]). A checker may answer `facts` for each
//! module it signed; every module that imports one, whatever discipline checks
//! it, is sent back to that checker in `caller` mode, which judges only the
//! uses of those imports. The compiler forwards the facts untouched and never
//! reads what they say.

use super::imports::Exports;
use super::protocol::{Import, Request, Response};
use super::{cache, erase, failure, unknown, CheckerRunner, Discipline, Registry};
use crate::{ProjectConfig, ProjectError, SourceFile};
use std::collections::BTreeSet;

/// A checker's facts about a module its signature does not export would bind
/// no caller, so they are the checker's fault, never a silent no-op.
pub(super) fn signed(
    response: &Response,
    source: &SourceFile,
    discipline: &Discipline,
) -> Result<(), ProjectError> {
    let modules: Vec<String> = blocks(&response.signature)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    match response
        .facts
        .keys()
        .find(|module| !modules.contains(module))
    {
        Some(module) => Err(failure(
            &source.path,
            discipline,
            &format!("wrote facts for module `{module}`, which its signature does not export"),
        )),
        None => Ok(()),
    }
}

/// One module as the seam reached it: the source its author wrote, the
/// discipline that checks it, and the imports its own checker already
/// received, whose facts that checker judged in its `module` request.
pub(super) struct Visit {
    source: SourceFile,
    discipline: String,
    received: Vec<String>,
}

impl Visit {
    pub(super) fn new(config: &ProjectConfig, source: &SourceFile, exports: &Exports) -> Self {
        let discipline = super::select(config, &source.source).to_string();
        let received = if discipline == super::HM {
            Vec::new()
        } else {
            exports
                .for_source(config, source)
                .into_iter()
                .map(|import| import.name)
                .collect()
        };
        Self {
            source: source.clone(),
            discipline,
            received,
        }
    }

    /// The facts this module's own checker has not judged: every promise of
    /// another discipline, and one of its own discipline that reached it
    /// after its check (a module of a namespace it shares, visited later).
    fn unjudged(&self, import: &Import) -> bool {
        !import.facts.is_empty()
            && (import.discipline != self.discipline || !self.received.contains(&import.name))
    }
}

/// After every module is checked, so every promise is known whatever the
/// order: each discipline that wrote facts about a module a source can
/// name, by import or by a namespace they share, judges how the source uses
/// it.
///
/// # Errors
/// Every caller check's rejection, or any `discipline-error` of running one.
pub(super) fn every_caller(
    config: &ProjectConfig,
    registry: &Registry,
    runner: &dyn CheckerRunner,
    visits: &[Visit],
    exports: &Exports,
) -> Result<(), Vec<ProjectError>> {
    let errors: Vec<ProjectError> = visits
        .iter()
        .filter_map(|visit| {
            callers(
                config,
                registry,
                runner,
                visit,
                &exports.visible(&visit.source),
            )
            .err()
        })
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn callers(
    config: &ProjectConfig,
    registry: &Registry,
    runner: &dyn CheckerRunner,
    visit: &Visit,
    imports: &[Import],
) -> Result<(), ProjectError> {
    let unjudged: Vec<Import> = imports
        .iter()
        .filter(|import| visit.unjudged(import))
        .cloned()
        .collect();
    let owners: BTreeSet<&str> = unjudged
        .iter()
        .map(|import| import.discipline.as_str())
        .collect();
    owners
        .into_iter()
        .try_for_each(|owner| judged(config, registry, runner, visit, owner, imports, &unjudged))
}

fn judged(
    config: &ProjectConfig,
    registry: &Registry,
    runner: &dyn CheckerRunner,
    visit: &Visit,
    owner: &str,
    visible: &[Import],
    unjudged: &[Import],
) -> Result<(), ProjectError> {
    let discipline = registry
        .get(owner)
        .ok_or_else(|| unknown(&visit.source.path, owner, &visit.source.source))?;
    let request = if visit.discipline == owner {
        Request::new(&visit.source, config, visible.to_vec())
    } else {
        let promised = unjudged
            .iter()
            .filter(|import| import.discipline == owner)
            .cloned()
            .collect();
        Request::caller(&visit.source, config, promised)
    };
    let response = cache::run_cached(config, discipline, runner, &request)
        .map_err(|message| failure(&visit.source.path, discipline, &message))?;
    if response.accepted() {
        return Ok(());
    }
    Err(erase::rejected(
        &visit.source,
        discipline,
        &response.diagnostics,
    ))
}

/// The `signature Name` blocks of a checker's text, each with its name.
pub(super) fn blocks(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        match line.strip_prefix("signature ") {
            Some(name) => out.push((name.trim().to_string(), format!("{line}\n"))),
            None => {
                if let Some((_, block)) = out.last_mut() {
                    block.push_str(line);
                    block.push('\n');
                }
            }
        }
    }
    out
}
