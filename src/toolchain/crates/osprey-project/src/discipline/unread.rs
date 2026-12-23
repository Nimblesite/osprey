//! Contract lines in a module no checker reads. Implements
//! [TYPES-DISCIPLINE-UNREAD] (docs/specs/language/0050-TypeDisciplines.md).
//!
//! Whoever writes `// @requires index >= 0` above a function believes it is
//! enforced. In a module that names no discipline nothing reads the line, so
//! the module is warned about, once, instead of passing in silence (#828).

use super::{marker, select, HM, INSTALL_ROOT};
use crate::ProjectError;
use osprey_syntax::comments::Comment;
use osprey_syntax::Flavor;
use std::path::Path;

/// The words a contract line opens with, without their `@`.
const CONTRACT_WORDS: [&str; 5] = ["bound", "requires", "ensures", "law", "demands"];

/// One warning for a module whose contract lines nothing checks, placed at the
/// first of them. `None` when its header or its project names a discipline,
/// when `types=hm` says that nothing should read them, and in an installed
/// package, which is its author's to correct and not its user's.
#[must_use]
pub fn unread_contracts(path: &Path, source: &str, flavor: Flavor) -> Option<ProjectError> {
    // Most modules hold no `@` word at all, so they skip the comment scan.
    if marker(source).is_some() || !CONTRACT_WORDS.iter().any(|word| holds(source, word)) {
        return None;
    }
    let comments = osprey_syntax::comments::comments(source, flavor);
    let mut lines = comments.iter().filter(|line| is_contract(flavor, line));
    let first = lines.next()?;
    let count = lines.count() + 1;
    let placed = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    (!is_installed(&placed) && !is_checked(&placed, source))
        .then(|| warning(path, flavor, first, count))
}

/// Whether the project that lists `file` names a discipline for its modules.
fn is_checked(file: &Path, source: &str) -> bool {
    crate::project_root(file).is_some_and(|root| {
        crate::manifest_config(&root).is_some_and(|config| {
            config.contains_source(&root, file) && select(&config, source) != HM
        })
    })
}

fn is_installed(file: &Path) -> bool {
    file.ancestors().any(|above| above.ends_with(INSTALL_ROOT))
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

fn is_contract(flavor: Flavor, comment: &Comment) -> bool {
    let slashes = if flavor == Flavor::Python { '#' } else { '/' };
    // `/* … */` is no contract line in any flavor, and documentation tools
    // give `@requires` a meaning of their own there.
    comment
        .text
        .strip_prefix(slashes)
        .filter(|line| !line.starts_with('*'))
        .and_then(|line| line.trim_start_matches(slashes).trim().strip_prefix('@'))
        .is_some_and(|contract| CONTRACT_WORDS.iter().any(|word| opens_with(contract, word)))
}

fn warning(path: &Path, flavor: Flavor, first: &Comment, count: usize) -> ProjectError {
    let opener = if flavor == Flavor::Python { "#" } else { "//" };
    let lines = if count == 1 {
        "contract line".to_owned()
    } else {
        format!("{count} contract lines")
    };
    ProjectError {
        message: format!(
            "Nothing checks the {lines} in this module, because it names no type discipline. \
             Name one at the top of the file with `{opener} osprey: types=<name>`, or write \
             `{opener} osprey: types=hm` to leave its contracts unchecked."
        ),
        path: Some(path.to_path_buf()),
        line: usize::try_from(first.position.line).ok(),
        column: usize::try_from(first.position.column).ok(),
    }
}
