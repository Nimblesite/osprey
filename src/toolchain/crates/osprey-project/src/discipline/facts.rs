//! Promises a discipline makes about a module's exports, held for every
//! caller ([TYPES-DISCIPLINE-FACTS]). A checker may answer `facts` for each
//! module it signed; every module that imports one, whatever discipline checks
//! it, is sent back to that checker in `caller` mode, which judges only the
//! uses of those imports. The compiler forwards the facts untouched and never
//! reads what they say.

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

/// Every discipline other than `own` that wrote facts about an import of
/// `source` judges how `source` uses it; the first refusal is the module's.
///
/// # Errors
/// A caller check's rejection, or any `discipline-error` of running it.
pub(super) fn callers(
    config: &ProjectConfig,
    registry: &Registry,
    runner: &dyn CheckerRunner,
    source: &SourceFile,
    own: &str,
    imports: &[Import],
) -> Result<(), ProjectError> {
    let owners: BTreeSet<&str> = imports
        .iter()
        .filter(|import| !import.facts.is_empty() && import.discipline != own)
        .map(|import| import.discipline.as_str())
        .collect();
    owners
        .into_iter()
        .try_for_each(|owner| judged(config, registry, runner, source, owner, imports))
}

fn judged(
    config: &ProjectConfig,
    registry: &Registry,
    runner: &dyn CheckerRunner,
    source: &SourceFile,
    owner: &str,
    imports: &[Import],
) -> Result<(), ProjectError> {
    let discipline = registry
        .get(owner)
        .ok_or_else(|| unknown(&source.path, owner, &source.source))?;
    let promised = imports
        .iter()
        .filter(|import| import.discipline == owner)
        .cloned()
        .collect();
    let request = Request::caller(source, config, promised);
    let response = cache::run_cached(config, discipline, runner, &request)
        .map_err(|message| failure(&source.path, discipline, &message))?;
    if response.accepted() {
        return Ok(());
    }
    Err(erase::rejected(source, discipline, &response.diagnostics))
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
