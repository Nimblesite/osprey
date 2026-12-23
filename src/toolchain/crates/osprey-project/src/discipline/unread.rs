//! Contract lines in a module no checker reads. Implements
//! [TYPES-DISCIPLINE-UNREAD] (docs/specs/language/0050-TypeDisciplines.md).
//!
//! Whoever writes `// @requires index >= 0` above a function believes it is
//! enforced. In a module that names no discipline nothing reads the line, so
//! it is refused where it stands instead of passing for a comment (#828).

use super::{marker, HM};
use crate::{ProjectConfig, ProjectError, SourceFile};
use osprey_syntax::comments::Comment;
use osprey_syntax::Flavor;
use std::path::Path;

/// The words a contract line opens with, without their `@`.
const CONTRACT_WORDS: [&str; 5] = ["bound", "requires", "ensures", "law", "demands"];

/// Every contract line of the project's own modules that nothing checks. An
/// installed package is its author's to correct, not its user's.
pub(super) fn in_project(config: &ProjectConfig, sources: &[SourceFile]) -> Vec<ProjectError> {
    if config.types.as_deref().is_some_and(|name| name != HM) {
        return Vec::new();
    }
    sources
        .iter()
        .filter(|source| !is_installed(config, &source.path))
        .flat_map(|source| in_module(&source.path, &source.source, source.flavor))
        .collect()
}

fn is_installed(config: &ProjectConfig, path: &Path) -> bool {
    path.strip_prefix(&config.directory)
        .is_ok_and(|inside| inside.starts_with(super::INSTALL_ROOT))
}

/// [`in_module`] for a file whose flavor is its own marker's or extension's.
#[must_use]
pub fn unread_contracts(path: &Path, source: &str) -> Vec<ProjectError> {
    osprey_syntax::resolve_flavor(None, &path.to_string_lossy(), source)
        .map_or_else(|_| Vec::new(), |flavor| in_module(path, source, flavor))
}

/// The contract lines of one module, unless its header names a discipline:
/// that checker reads them, and `types=hm` says that nothing should.
fn in_module(path: &Path, source: &str, flavor: Flavor) -> Vec<ProjectError> {
    // Most modules hold no `@` word at all, so they skip the comment scan.
    if marker(source).is_some() || !CONTRACT_WORDS.iter().any(|word| holds(source, word)) {
        return Vec::new();
    }
    osprey_syntax::comments::comments(source, flavor)
        .iter()
        .filter_map(|comment| unread(path, flavor, comment))
        .collect()
}

fn holds(source: &str, word: &str) -> bool {
    source
        .match_indices('@')
        .any(|(at, _)| opens_with(source.get(at + 1..).unwrap_or_default(), word))
}

/// Whether `text` starts with the whole word `word`, in any letter case.
fn opens_with(text: &str, word: &str) -> bool {
    let next = text.as_bytes().get(word.len());
    text.get(..word.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(word))
        && next.is_none_or(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_')
}

fn unread(path: &Path, flavor: Flavor, comment: &Comment) -> Option<ProjectError> {
    let slashes = if flavor == Flavor::Python { '#' } else { '/' };
    let line = comment.text.strip_prefix(slashes)?;
    // `/* … */` is no contract line in any flavor, and documentation tools
    // give `@requires` a meaning of their own there.
    if line.starts_with('*') {
        return None;
    }
    let written = line.trim_start_matches(slashes).trim();
    let contract = written.strip_prefix('@')?;
    if !CONTRACT_WORDS.iter().any(|word| opens_with(contract, word)) {
        return None;
    }
    let row = usize::try_from(comment.position.line).ok()?;
    let column = usize::try_from(comment.position.column).ok()?;
    let opener = if flavor == Flavor::Python { "#" } else { "//" };
    Some(ProjectError {
        message: format!(
            "Nothing checks the contract `{written}`, because this module names no type discipline. \
             Name one at the top of the file with `{opener} osprey: types=<name>`, or write \
             `{opener} osprey: types=hm` to leave its contracts unchecked."
        ),
        path: Some(path.to_path_buf()),
        line: Some(row),
        column: Some(column),
    })
}
