//! Dependency tree-shaking ([FLAVOR-DART-REACHABILITY]).
//!
//! Every declaration of the entry library's own package is kept. A function,
//! class or extension member of a dependency package is kept only when a
//! kept declaration names it. Names are gathered conservatively, as every
//! identifier-shaped string in the declaration, so a declaration that might
//! be referenced is kept. Removed declarations are never lowered, so their
//! unsupported forms cannot fail a program that never runs them.

use super::ast::{DartDecl, DartFile};
use super::library::DartLibrary;
use super::library_parts::SyntaxFile;
use std::collections::{BTreeMap, BTreeSet};

/// Every function lowering calls though no source names it.
const SYNTHESIZED_CALLS: [&str; 1] = [super::lower_expr::MATCHER_WRAPPER];

/// Drop the dependency declarations no kept declaration names. The roots
/// are the packages no other package imports, and files outside any package.
pub(super) fn prune(files: &mut [SyntaxFile], libraries: &[Option<DartLibrary<'_>>]) {
    let imported = imported_packages(files, libraries);
    let rooted: Vec<bool> = libraries
        .iter()
        .map(|library| library.is_none_or(|library| !imported.contains(library.package)))
        .collect();
    if rooted.iter().all(|rooted| *rooted) {
        return;
    }
    let live = live_names(files, &rooted);
    for (file, rooted) in files.iter_mut().zip(&rooted) {
        if let (Some((file, _)), false) = (file.as_mut(), rooted) {
            retain_live(file, &live);
        }
    }
}

/// Every package another package imports through a `package:` URI.
fn imported_packages(
    files: &[SyntaxFile],
    libraries: &[Option<DartLibrary<'_>>],
) -> BTreeSet<String> {
    let mut imported = BTreeSet::new();
    for (file, library) in files.iter().zip(libraries) {
        let Some((file, _)) = file else { continue };
        let own = library.map(|library| library.package);
        for decl in &file.decls {
            let (DartDecl::Import { uri, .. } | DartDecl::Export { uri, .. }) = decl else {
                continue;
            };
            let Some(package) = uri
                .strip_prefix("package:")
                .and_then(|rest| rest.split('/').next())
            else {
                continue;
            };
            if own != Some(package) {
                let _ = imported.insert(package.to_owned());
            }
        }
    }
    imported
}

/// The names of every prunable declaration that is reached.
fn live_names(files: &[SyntaxFile], rooted: &[bool]) -> BTreeSet<String> {
    // Functions lowering calls without the source naming them.
    let mut referenced: BTreeSet<String> = SYNTHESIZED_CALLS
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    let mut pending: Vec<(Vec<String>, &DartDecl)> = Vec::new();
    for (file, rooted) in files.iter().zip(rooted) {
        let Some((file, _)) = file else { continue };
        let members = extension_members(file);
        for decl in &file.decls {
            match prunable_names(decl, &members) {
                Some(names) if !rooted => pending.push((names, decl)),
                // The member index names every member; it reaches none.
                _ if matches!(decl, DartDecl::Extension(_)) => {}
                _ => referenced.extend(identifiers(decl)),
            }
        }
    }
    let mut live = BTreeSet::new();
    while let Some(index) = pending
        .iter()
        .position(|(names, _)| names.iter().any(|name| referenced.contains(name)))
    {
        let (names, decl) = pending.swap_remove(index);
        referenced.extend(identifiers(decl));
        live.extend(names);
    }
    live
}

fn retain_live(file: &mut DartFile, live: &BTreeSet<String>) {
    let members = extension_members(file);
    file.decls.retain(|decl| {
        prunable_names(decl, &members).is_none_or(|names| names.iter().any(|n| live.contains(n)))
    });
    for decl in &mut file.decls {
        if let DartDecl::Extension(members) = decl {
            members.retain(|member| live.contains(&member.function));
        }
    }
}

/// Each extension function's member name.
fn extension_members(file: &DartFile) -> BTreeMap<String, String> {
    file.decls
        .iter()
        .filter_map(|decl| match decl {
            DartDecl::Extension(members) => Some(members),
            _ => None,
        })
        .flatten()
        .map(|member| (member.function.clone(), member.member.clone()))
        .collect()
}

/// The names a prunable declaration is reached by: a function, an extension
/// function (by its member name too) or a class.
fn prunable_names(decl: &DartDecl, members: &BTreeMap<String, String>) -> Option<Vec<String>> {
    match decl {
        DartDecl::Function(function) => {
            let mut names = vec![function.name.clone()];
            names.extend(members.get(&function.name).cloned());
            Some(names)
        }
        DartDecl::Class(class) => Some(vec![class.name.clone()]),
        _ => None,
    }
}

/// Every identifier-shaped string literal in the declaration's syntax tree.
pub(super) fn identifiers(decl: &DartDecl) -> Vec<String> {
    let text = format!("{decl:?}");
    let mut words = Vec::new();
    let mut chars = text.chars();
    while chars.any(|c| c == '"') {
        let mut word = String::new();
        let mut escaped = false;
        for c in chars.by_ref() {
            match (escaped, c) {
                (false, '\\') => escaped = true,
                (false, '"') => break,
                _ => {
                    escaped = false;
                    word.push(c);
                }
            }
        }
        if is_identifier(&word) {
            words.push(word);
        }
    }
    words
}

fn is_identifier(word: &str) -> bool {
    let mut chars = word.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_' || first == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}
