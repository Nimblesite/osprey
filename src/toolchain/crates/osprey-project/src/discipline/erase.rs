//! Turning a checker's answer into the source the assembler sees
//! ([TYPES-DISCIPLINE-SEAM], [TYPES-DISCIPLINE-BOUNDARY]): the erased module
//! is parsed by the ordinary frontend of its flavor and every `module` in it
//! is ascribed to the signature the checker wrote, so `check_program` later
//! holds the erased code to that signature and importers see nothing else.

use super::protocol::{Diagnostic, Erased, Response};
use super::{failure, Discipline, ERROR_PREFIX};
use crate::{ProjectError, SourceFile};
use osprey_ast::{Program, SignatureAscription, SignatureItem, Stmt, SymbolPath};
use osprey_syntax::Flavor;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The erased source for `original` from an accepted response, or the
/// checker's diagnostics from a rejected one. When `allow_extra` is true
/// (compiler-signed modules whose inferred signature omits exported `type` and
/// `let` declarations, [TYPES-DISCIPLINE-SIGNED]), those omitted exports remain
/// visible instead of failing with `extra export ... requires + extra`; an
/// explicit checker-authored signature seals strictly (`allow_extra: false`).
pub(super) fn erased_source(
    original: &SourceFile,
    discipline: &Discipline,
    response: Response,
    allow_extra: bool,
) -> Result<SourceFile, ProjectError> {
    if !response.accepted() {
        return Err(rejected(original, discipline, &response.diagnostics));
    }
    let Some(erased) = response.erased else {
        return Err(failure(
            &original.path,
            discipline,
            "accepted the module but wrote no erased module",
        ));
    };
    let signatures = parse(
        &response.signature,
        Flavor::Ml,
        &original.path,
        discipline,
        "signature",
    )?;
    check_tags(
        &response.effect_disciplines,
        &signatures,
        original,
        discipline,
    )?;
    let mut file = erased_file(original, discipline, erased)?;
    ascribe(
        &mut file.program,
        &signatures,
        &original.path,
        discipline,
        allow_extra,
    )?;
    file.discipline = Some(crate::Checked {
        name: discipline.name.clone(),
        effect_disciplines: response.effect_disciplines,
    });
    Ok(file)
}

/// The erased module a checker wrote, parsed by the frontend of the flavor
/// it names, before any signature is ascribed to it.
pub(super) fn erased_file(
    original: &SourceFile,
    discipline: &Discipline,
    erased: Erased,
) -> Result<SourceFile, ProjectError> {
    let flavor = erased.flavor.parse::<Flavor>().map_err(|error| {
        failure(
            &original.path,
            discipline,
            &format!("named an unknown flavor: {error}"),
        )
    })?;
    let program = parse(
        &erased.source,
        flavor,
        &original.path,
        discipline,
        "erased module",
    )?;
    Ok(SourceFile {
        path: original.path.clone(),
        flavor,
        source: erased.source,
        program,
        discipline: None,
    })
}

/// [VERIFY-EFFECTS-ANYWHERE]: a tag guards an effect the checker's signature
/// exports, in the checker's own discipline. A tag on anything else would
/// guard nothing, and a tag naming another discipline would speak for it, so
/// either is the checker's fault and never a silent no-op.
fn check_tags(
    tags: &BTreeMap<String, String>,
    signatures: &Program,
    original: &SourceFile,
    discipline: &Discipline,
) -> Result<(), ProjectError> {
    let exported = exported_effects(signatures);
    let fault = tags.iter().find_map(|(effect, required)| {
        if !exported.contains(effect) {
            return Some(format!(
                "tagged effect `{effect}`, which its signature does not export"
            ));
        }
        (*required != discipline.name).then(|| {
            format!("tagged effect `{effect}` with discipline `{required}`, which is not its own")
        })
    });
    fault.map_or(Ok(()), |message| {
        Err(failure(&original.path, discipline, &message))
    })
}

/// Every effect the signatures export, as `Module::Effect`.
fn exported_effects(signatures: &Program) -> BTreeSet<String> {
    let effects = |statement: &Stmt| match statement {
        Stmt::Signature { name, items, .. } => items
            .iter()
            .filter_map(|item| match item {
                SignatureItem::Effect { name: effect, .. } => Some(format!("{name}::{effect}")),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    signatures.statements.iter().flat_map(effects).collect()
}

/// The first diagnostic of a rejection, prefixed `<name>/`; the rest are
/// joined on following lines so nothing the checker said is lost.
pub(super) fn rejected(
    original: &SourceFile,
    discipline: &Discipline,
    diagnostics: &[Diagnostic],
) -> ProjectError {
    let text = diagnostics
        .iter()
        .map(|d| format!("{}/{}: {}", discipline.name, d.code, d.message))
        .collect::<Vec<_>>()
        .join("\n");
    let first = diagnostics.first();
    ProjectError {
        message: if text.is_empty() {
            format!(
                "{ERROR_PREFIX}: checker `{}` rejected the module without a diagnostic",
                discipline.package
            )
        } else {
            text
        },
        path: Some(original.path.clone()),
        line: first.and_then(|d| d.line),
        column: first.and_then(|d| d.column),
    }
}

fn parse(
    text: &str,
    flavor: Flavor,
    path: &Path,
    discipline: &Discipline,
    what: &str,
) -> Result<Program, ProjectError> {
    let parsed = osprey_syntax::parse_program_with_flavor(text, flavor);
    match parsed.errors.first() {
        None => Ok(parsed.program),
        Some(error) => Err(failure(
            path,
            discipline,
            &format!(
                "wrote a {what} the {flavor} frontend cannot parse: {}:{}: {}",
                error.position.line, error.position.column, error.message
            ),
        )),
    }
}

/// Declare the signature statements and ascribe every module to the signature
/// of its own name; a module the checker wrote no signature for is the
/// checker's fault ([TYPES-DISCIPLINE-SEAM]).
fn ascribe(
    program: &mut Program,
    signatures: &Program,
    path: &Path,
    discipline: &Discipline,
    allow_extra: bool,
) -> Result<(), ProjectError> {
    let names: Vec<String> = signatures
        .statements
        .iter()
        .filter_map(|stmt| match stmt {
            Stmt::Signature { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();
    let missing = ascribe_all(&mut program.statements, &names, allow_extra);
    if let Some(module) = missing.first() {
        return Err(failure(
            path,
            discipline,
            &format!("wrote no signature for module `{module}`"),
        ));
    }
    declare(&mut program.statements, &signatures.statements);
    Ok(())
}

/// Put each signature in front of the statements that hold the module
/// ascribed to it: at the top level, or inside the file-scoped `namespace`
/// the module lives in. A signature above that `namespace` would be declared
/// in the project's default namespace, where the module never looks.
fn declare(statements: &mut Vec<Stmt>, signatures: &[Stmt]) {
    for statement in statements.iter_mut() {
        if let Stmt::Namespace { body, .. } = statement {
            declare(body, signatures);
        }
    }
    let here: Vec<Stmt> = signatures
        .iter()
        .filter(|one| ascribes(statements, one))
        .cloned()
        .collect();
    drop(statements.splice(0..0, here));
}

/// Whether a module directly in `statements` is ascribed to `signature`.
fn ascribes(statements: &[Stmt], signature: &Stmt) -> bool {
    let Stmt::Signature { name, .. } = signature else {
        return false;
    };
    statements.iter().any(|statement| {
        matches!(statement, Stmt::Module { path, .. } if path.segments.join("::") == *name)
    })
}

/// Ascribe modules at the top level and inside file-scoped namespaces,
/// returning the modules with no signature of their name.
fn ascribe_all(statements: &mut [Stmt], names: &[String], allow_extra: bool) -> Vec<String> {
    let mut missing = Vec::new();
    for statement in statements {
        match statement {
            Stmt::Module {
                path, signature, ..
            } => {
                let name = path.segments.join("::");
                if names.contains(&name) {
                    *signature = Some(SignatureAscription {
                        path: SymbolPath::new(path.segments.clone()),
                        allow_extra,
                    });
                } else {
                    missing.push(name);
                }
            }
            Stmt::Namespace { body, .. } => {
                missing.append(&mut ascribe_all(body, names, allow_extra));
            }
            _ => {}
        }
    }
    missing
}
