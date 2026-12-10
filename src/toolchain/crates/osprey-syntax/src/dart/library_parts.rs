//! [FLAVOR-DART-PARTS] Join Dart library source files before lowering their module.
use super::ast::{DartDecl, DartFile, PartOwner};
use super::library::DartLibrary;
use super::token::Comment;
use crate::{Parsed, SyntaxError};
use osprey_ast::Position;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type SourceInputs<'a> = [(&'a str, Option<DartLibrary<'a>>)];
pub(super) type SyntaxFile = Option<(DartFile, Vec<Comment>)>;
pub(super) type PartGroups = BTreeMap<usize, Vec<usize>>;

pub(super) fn collect_parts(
    sources: &SourceInputs<'_>,
    files: &[SyntaxFile],
    errors: &mut [Vec<SyntaxError>],
) -> PartGroups {
    let paths: BTreeMap<_, _> = sources
        .iter()
        .enumerate()
        .filter_map(|(index, (_, library))| Some((library.as_ref()?.namespace(), index)))
        .collect();
    let mut claimed = BTreeSet::new();
    let mut groups = BTreeMap::new();
    for (owner, file) in files.iter().enumerate() {
        let Some((file, _)) = file else { continue };
        for directive in &file.decls {
            let DartDecl::Part { uri, pos } = directive else {
                continue;
            };
            match resolve_part(owner, uri, &paths, sources, files) {
                Ok(index) if claimed.insert(index) => {
                    groups.entry(owner).or_insert_with(Vec::new).push(index);
                }
                Ok(_) => report(errors, owner, *pos, "part already belongs to a library"),
                Err(message) => report(errors, owner, *pos, message),
            }
        }
    }
    report_orphans(files, errors, &claimed);
    groups
}

fn resolve_part(
    owner: usize,
    uri: &str,
    paths: &BTreeMap<String, usize>,
    sources: &SourceInputs<'_>,
    files: &[SyntaxFile],
) -> Result<usize, &'static str> {
    let (.., Some(library)) = sources
        .get(owner)
        .ok_or("part requires a project library")?
    else {
        return Err("part requires a project library");
    };
    let target = library
        .import(uri, |_| false)?
        .and_then(|path| paths.get(&path).copied())
        .ok_or("library part source was not loaded")?;
    let Some((part, _)) = files.get(target).and_then(Option::as_ref) else {
        return Err("library part source has syntax errors");
    };
    if !valid_part(part, owner, target, sources, files) {
        return Err("part must declare this library as its owner");
    }
    Ok(target)
}

fn valid_part(
    part: &DartFile,
    owner: usize,
    target: usize,
    sources: &SourceInputs<'_>,
    files: &[SyntaxFile],
) -> bool {
    let (Some((owner_file, _)), Some((_, Some(owner_library))), Some((_, Some(target_library)))) = (
        files.get(owner).and_then(Option::as_ref),
        sources.get(owner),
        sources.get(target),
    ) else {
        return false;
    };
    let mut directives = part.decls.iter().filter(|decl| is_library_directive(decl));
    let Some(DartDecl::PartOf {
        owner: declared, ..
    }) = directives.next()
    else {
        return false;
    };
    if target == owner || directives.next().is_some() || target_library.entry == Some(true) {
        return false;
    }
    match declared {
        PartOwner::Uri(uri) => target_library
            .import(uri, |_| false)
            .ok()
            .flatten()
            .is_some_and(|path| path == owner_library.namespace()),
        PartOwner::Name(library) => owner_file
            .decls
            .iter()
            .any(|decl| matches!(decl, DartDecl::Library { name, .. } if name == library)),
    }
}

fn is_library_directive(decl: &DartDecl) -> bool {
    matches!(
        decl,
        DartDecl::Library { .. }
            | DartDecl::Import { .. }
            | DartDecl::Export { .. }
            | DartDecl::Part { .. }
            | DartDecl::PartOf { .. }
    )
}

fn report_orphans(
    files: &[SyntaxFile],
    errors: &mut [Vec<SyntaxError>],
    claimed: &BTreeSet<usize>,
) {
    for (index, file) in files
        .iter()
        .enumerate()
        .filter(|(index, _)| !claimed.contains(index))
    {
        let Some((file, _)) = file else { continue };
        for declaration in &file.decls {
            if let DartDecl::PartOf { pos, .. } = declaration {
                report(
                    errors,
                    index,
                    *pos,
                    "part of directive has no owning library",
                );
            }
        }
    }
}

/// Physical positions of part-file diagnostics stay independent of module assembly.
pub(super) fn remap_diagnostics(
    groups: &PartGroups,
    sources: &SourceInputs<'_>,
    outputs: &mut [Parsed],
) {
    for (&owner, parts) in groups {
        let Some(owner_result) = outputs.get_mut(owner) else {
            continue;
        };
        let offsets = line_offsets(owner, parts, sources);
        for mut error in std::mem::take(&mut owner_result.errors) {
            let (file, offset) = offsets
                .iter()
                .rev()
                .find(|(_, offset)| error.position.line > *offset)
                .copied()
                .unwrap_or((owner, 0));
            error.position.line = error.position.line.saturating_sub(offset);
            if let Some(result) = outputs.get_mut(file) {
                result.errors.push(error);
            }
        }
    }
}

fn line_offsets(owner: usize, parts: &[usize], sources: &SourceInputs<'_>) -> Vec<(usize, u32)> {
    let mut offset = 0_u32;
    std::iter::once(owner)
        .chain(parts.iter().copied())
        .filter_map(|file| {
            let (source, _) = sources.get(file)?;
            let origin = (file, offset);
            let lines = u32::try_from(source.bytes().filter(|byte| *byte == b'\n').count()).ok()?;
            offset = offset.saturating_add(lines).saturating_add(1);
            Some(origin)
        })
        .collect()
}

fn report(errors: &mut [Vec<SyntaxError>], file: usize, position: Position, message: &str) {
    if let Some(errors) = errors.get_mut(file) {
        errors.push(SyntaxError {
            position,
            message: format!("Dart flavor: {message}"),
        });
    }
}
