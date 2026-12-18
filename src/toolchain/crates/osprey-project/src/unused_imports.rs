//! Imports nothing resolves through. Implements [MODULES-IMPORT-UNUSED].
//!
//! An import is a dependency the reader must account for; one no name uses
//! is a dependency that is not there. Resolution records each import binding
//! a name resolved through (a qualified path, a bare member, a type, a
//! method-style call), so an import none of whose bindings was used is
//! reported once, spelled as written; a file-level import is used when a
//! name of any namespace block of its file resolves through it. A module of the importing namespace resolves
//! before any import, so importing it is also reported, except from a
//! Python-flavor file, which names a sibling module only through an import.
//! A project with a discipline is not reported at all: the discipline's
//! checker reads every file's imports directly. A wildcard import
//! binds names nobody wrote, so it is never reported.

use std::collections::BTreeSet;

use osprey_ast::{ImportDecl, ImportMember, ImportSelection};

use crate::contribution::Contribution;
use crate::model::SymbolKey;
use crate::{ProjectWarning, SourceMetadata};

use osprey_types::UNUSED_IMPORT;

/// One warning per import of `contributions` whose bindings `used` never names.
pub(crate) fn warnings(
    contributions: &[Contribution],
    used: &BTreeSet<(usize, String)>,
    referenced: &BTreeSet<(usize, SymbolKey)>,
    sources: &[SourceMetadata],
) -> Vec<ProjectWarning> {
    // A discipline's checker reads imports itself: each importing file's
    // checker receives the imported modules' export signatures
    // ([TYPES-DISCIPLINE-REGISTRY]), so in a project with a discipline every
    // import is used whether or not a name resolves through it.
    if sources.iter().any(|source| source.discipline.is_some()) {
        return Vec::new();
    }
    contributions
        .iter()
        .enumerate()
        .flat_map(|(index, contribution)| {
            contribution
                .imports
                .iter()
                .filter(|import| import.position.is_some())
                .filter(move |import| copies(contributions, index, import).next() == Some(index))
                .filter(move |import| {
                    copies(contributions, index, import).all(|copy| unused(copy, import, used))
                })
                .filter(move |import| !python_sibling(contribution, import, sources))
                .filter_map(move |import| {
                    warning_for(
                        contributions,
                        index,
                        contribution,
                        import,
                        referenced,
                        sources,
                    )
                })
        })
        .collect()
}

/// The contributions holding `import`: a file-level import is copied into
/// every namespace block of its file, and a use in any of them counts.
fn copies<'a>(
    contributions: &'a [Contribution],
    index: usize,
    import: &'a ImportDecl,
) -> impl Iterator<Item = usize> + 'a {
    let source = contributions.get(index).map(|owner| owner.source);
    contributions
        .iter()
        .enumerate()
        .filter(move |(other, contribution)| {
            *other == index
                || (import.position.is_some()
                    && Some(contribution.source) == source
                    && contribution
                        .imports
                        .iter()
                        .any(|held| held.position == import.position))
        })
        .map(|(other, _)| other)
}

/// A Python-flavor file names its sibling modules only through an import, as
/// Python does, so its import of a module of its own namespace is required by
/// the flavor, not unused.
fn python_sibling(
    contribution: &Contribution,
    import: &ImportDecl,
    sources: &[SourceMetadata],
) -> bool {
    let python = sources
        .get(contribution.source)
        .is_some_and(|source| source.flavor == osprey_syntax::Flavor::Python);
    python && import.target.namespace.label() == contribution.namespace.label()
}

fn unused(index: usize, import: &ImportDecl, used: &BTreeSet<(usize, String)>) -> bool {
    let bindings = bindings(import);
    !bindings.is_empty()
        && bindings
            .into_iter()
            .all(|binding| !used.contains(&(index, binding)))
}

fn warning_for(
    contributions: &[Contribution],
    index: usize,
    contribution: &Contribution,
    import: &ImportDecl,
    referenced: &BTreeSet<(usize, SymbolKey)>,
    sources: &[SourceMetadata],
) -> Option<ProjectWarning> {
    let owners: Vec<_> = copies(contributions, index, import).collect();
    let named = references_import(&owners, import, referenced);
    let source = sources.get(contribution.source);
    let is_dart = source.is_some_and(|meta| meta.flavor == osprey_syntax::Flavor::Dart);
    // In Dart every file is its own library, so importing a sibling file in
    // the same lowered namespace is required whenever the file uses it (#685).
    if is_dart && named && import.target.namespace.label() == contribution.namespace.label() {
        return None;
    }
    let display = is_dart
        .then(|| source.and_then(|meta| written_dart_import(meta, import.position)))
        .flatten()
        .unwrap_or_else(|| spelled(import));
    Some(ProjectWarning {
        rule: UNUSED_IMPORT,
        message: message(import, &display, named),
        position: crate::advice::position(import.position, contribution.source, sources),
    })
}

/// Whether any symbol of `import` (or its specific selected members) is
/// referenced by `owners`.
fn references_import(
    owners: &[usize],
    import: &ImportDecl,
    referenced: &BTreeSet<(usize, SymbolKey)>,
) -> bool {
    let target = target(import);
    referenced.iter().any(|(owner, key)| {
        owners.contains(owner)
            && key.namespace == target.namespace
            && key.path.starts_with(&target.path)
            && member_referenced(&import.selection, key.path.get(target.path.len()))
    })
}

fn member_referenced(selection: &ImportSelection, symbol: Option<&String>) -> bool {
    match selection {
        ImportSelection::Members(members) => symbol.is_some_and(|sym| {
            members
                .iter()
                .any(|m| sym == &m.name || sym.starts_with(&format!("{}_", m.name)))
        }),
        ImportSelection::Whole | ImportSelection::Wildcard => true,
    }
}

/// The Dart import clause as the user wrote it (without leading `import` or
/// trailing `;`), so diagnostics name the user's import rather than a lowered
/// Osprey module path (#685).
fn written_dart_import(
    meta: &SourceMetadata,
    position: Option<osprey_ast::Position>,
) -> Option<String> {
    let line = usize::try_from(position?.line.checked_sub(meta.global_line_start)?).ok()?;
    let raw = meta.source.lines().nth(line)?.trim();
    let stmt = raw.split(';').next().unwrap_or(raw).trim();
    let clause = stmt.strip_prefix("import")?.trim();
    (!clause.is_empty()).then(|| clause.to_owned())
}

/// "never used" when no name of the file refers to the imported target at
/// all; "redundant" when names do, through the file's own namespace.
fn message(import: &ImportDecl, display: &str, named: bool) -> String {
    if named {
        let module = target(import).source_name();
        format!(
            "The import `{display}` is not needed because `{module}` is already in this file's namespace. Remove it."
        )
    } else {
        format!("The import `{display}` is never used. Remove it.")
    }
}

fn target(import: &ImportDecl) -> SymbolKey {
    SymbolKey::new(
        import.target.namespace.label(),
        import.target.path.segments.clone(),
    )
}

/// The local names an import introduces.
fn bindings(import: &ImportDecl) -> Vec<String> {
    match &import.selection {
        ImportSelection::Whole => crate::imports::whole_alias(import).into_iter().collect(),
        ImportSelection::Members(members) => members
            .iter()
            .map(|member| member.alias.clone().unwrap_or_else(|| member.name.clone()))
            .collect(),
        ImportSelection::Wildcard => Vec::new(),
    }
}

/// The import as Default writes it: `a::B`, `a::B as C` or `a::B::{x, y as z}`.
fn spelled(import: &ImportDecl) -> String {
    let target = target(import).source_name();
    match &import.selection {
        ImportSelection::Whole => match &import.alias {
            Some(alias) => format!("{target} as {alias}"),
            None => target,
        },
        ImportSelection::Members(members) => {
            let listed: Vec<String> = members.iter().map(member).collect();
            format!("{target}::{{{}}}", listed.join(", "))
        }
        ImportSelection::Wildcard => format!("{target}::*"),
    }
}

fn member(member: &ImportMember) -> String {
    match &member.alias {
        Some(alias) => format!("{} as {alias}", member.name),
        None => member.name.clone(),
    }
}
