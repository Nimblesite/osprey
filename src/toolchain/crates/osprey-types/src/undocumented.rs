//! Undocumented and unexampled public API. Implements [DOC-EXPORT-REQUIRED]
//! and [DOC-EXPORT-EXAMPLE-REQUIRED].
//!
//! An exported declaration is a library's contract with its callers, so it
//! must say what it is for. A module that exports anything must be documented
//! too, by an outer or an inner comment. Variants and fields are documented by
//! their type ([DOC-ATTACH]), so a documented type covers its constructors.
//!
//! A documented export a caller can call or read (a function, value, extern or
//! effect operation) must also show an example. Types, modules and signatures
//! are covered by the examples of the members that use them.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use osprey_ast::{DocComment, ModuleItem, Position, Program, Stmt, Visibility};
use osprey_syntax::Flavor;

use crate::TypeWarning;

/// Shared rule identifier for compiler and editor diagnostics.
pub const UNDOCUMENTED_EXPORT: &str = "undocumented-export";

/// Shared rule identifier for an export whose documentation shows no example.
pub const UNEXAMPLED_EXPORT: &str = "unexampled-export";

/// Every undocumented or unexampled export in `program`, written in
/// `flavor`, in source order. Each warning names the missing piece, then
/// how to add it in the flavor's own doc comment.
#[must_use]
pub(crate) fn documentation_warnings(program: &Program, flavor: Flavor) -> Vec<TypeWarning> {
    let mut warnings = Vec::new();
    statements(&program.statements, &mut warnings);
    let comment = doc_comment(flavor);
    for warning in &mut warnings {
        if warning.rule == UNEXAMPLED_EXPORT {
            write!(warning.message, " Add a `# Examples` section to its {comment} with an ```osprey block that uses it and an ```output block showing what it prints.").unwrap_or_default();
        } else {
            write!(
                warning.message,
                " Give it a {comment} that says what it is for."
            )
            .unwrap_or_default();
        }
    }
    warnings
}

/// How `flavor` spells a documentation comment.
const fn doc_comment(flavor: Flavor) -> &'static str {
    match flavor {
        Flavor::Default | Flavor::Dart => "`///` doc comment",
        Flavor::Ml => "`(** ... *)` doc comment",
        Flavor::Python | Flavor::Clojure => "docstring",
        Flavor::TypeScript => "`/** ... */` doc comment",
    }
}

fn statements(statements: &[Stmt], warnings: &mut Vec<TypeWarning>) {
    for statement in statements {
        match statement {
            Stmt::Namespace { name, .. } if crate::bundled::is_bundled_namespace(name.label()) => {}
            Stmt::Namespace { body, .. } => self::statements(body, warnings),
            Stmt::Module { .. } => module(statement, "", false, warnings),
            _ => {}
        }
    }
}

/// A module, its exported items, and the modules nested in it. One exported
/// as an item is reported once, as that item, never again as a module.
fn module(statement: &Stmt, owner: &str, exported: bool, warnings: &mut Vec<TypeWarning>) {
    let Stmt::Module {
        path,
        body,
        doc,
        inner_doc,
        position,
        ..
    } = statement
    else {
        return;
    };
    let name = qualified(owner, &path.to_string());
    let exports = body
        .iter()
        .any(|item| item.visibility == Visibility::Exported);
    if exports && !exported && doc.is_none() && inner_doc.is_none() {
        warnings.push(warning(
            format!("The module `{name}` exports code but has no doc comment."),
            *position,
            UNDOCUMENTED_EXPORT,
        ));
    }
    for (item, group) in body.iter().zip(groups(body)) {
        self::item(item, &name, group, warnings);
    }
}

/// Each item's place in the group of items sharing its source position.
fn groups(body: &[ModuleItem]) -> Vec<Group> {
    let mut sizes: HashMap<(u32, u32), usize> = HashMap::new();
    for at in body.iter().filter_map(source) {
        *sizes.entry(at).or_default() += 1;
    }
    let mut seen = HashSet::new();
    body.iter()
        .map(|item| {
            source(item).map_or(Group::Alone, |at| {
                match (seen.insert(at), sizes.get(&at).copied()) {
                    (false, _) => Group::Companion,
                    (true, Some(1) | None) => Group::Alone,
                    (true, Some(_)) => Group::Leader,
                }
            })
        })
        .collect()
}

/// Declarations a flavor's lowering generates from one source declaration
/// share its position ([DOC-EXPORT-COMPANION]). The first of them, the
/// leader, carries the source declaration's documentation, which covers its
/// companions; like a type, a leader is covered by the examples of the
/// members that use it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Alone,
    Leader,
    Companion,
}

fn source(item: &ModuleItem) -> Option<(u32, u32)> {
    let at = item.declaration.documented()?.position?;
    Some((at.line, at.column))
}

fn item(item: &ModuleItem, owner: &str, group: Group, warnings: &mut Vec<TypeWarning>) {
    let exported = item.visibility == Visibility::Exported;
    let declaration = item.declaration.as_ref();
    if exported
        && group != Group::Companion
        && let Some((kind, name, position)) = undocumented(declaration)
    {
        let name = qualified(owner, &name);
        warnings.push(warning(
            format!("The exported {kind} `{name}` has no doc comment."),
            position,
            UNDOCUMENTED_EXPORT,
        ));
    }
    if exported && group == Group::Alone {
        unexampled(declaration, owner, warnings);
    }
    module(declaration, owner, exported, warnings);
}

/// The kind, name and position of a declaration that carries no doc. A
/// module counts as documented by an outer or an inner comment.
fn undocumented(declaration: &Stmt) -> Option<(String, String, Option<Position>)> {
    if let Stmt::Module {
        path,
        doc,
        inner_doc,
        position,
        ..
    } = declaration
    {
        let documented = doc.is_some() || inner_doc.is_some();
        return (!documented).then(|| ("module".to_owned(), path.to_string(), *position));
    }
    let declared = declaration.documented()?;
    let kind = declared.kind.to_lowercase();
    declared
        .doc
        .is_none()
        .then(|| (kind, declared.name.to_owned(), declared.position))
}

/// Reports a documented callable export, or an operation of an exported
/// effect, whose documentation holds no example fence, or only empty ones. An undocumented
/// function, value or extern is already reported as undocumented.
fn unexampled(declaration: &Stmt, owner: &str, warnings: &mut Vec<TypeWarning>) {
    if let Stmt::Effect {
        name, operations, ..
    } = declaration
    {
        let effect = qualified(owner, name);
        for operation in operations
            .iter()
            .filter(|op| !shows_example(op.doc.as_ref()))
        {
            warnings.push(no_example(
                "operation",
                &format!("{effect}.{}", operation.name),
                operation.position,
            ));
        }
        return;
    }
    let Some(declared) = declaration.documented() else {
        return;
    };
    let callable = matches!(declared.kind, "Function" | "Value" | "Extern");
    if callable && declared.doc.is_some() && !shows_example(declared.doc) {
        let kind = declared.kind.to_lowercase();
        warnings.push(no_example(
            &kind,
            &qualified(owner, declared.name),
            declared.position,
        ));
    }
}

/// An example fence with nothing in it shows nothing.
fn shows_example(doc: Option<&DocComment>) -> bool {
    doc.is_some_and(|doc| {
        let mut examples = doc.examples.iter();
        examples.any(|example| !example.code.trim().is_empty())
    })
}

fn no_example(kind: &str, name: &str, position: Option<Position>) -> TypeWarning {
    warning(
        format!("The exported {kind} `{name}` has no example."),
        position,
        UNEXAMPLED_EXPORT,
    )
}

pub(crate) fn qualified(owner: &str, name: &str) -> String {
    if owner.is_empty() {
        name.to_owned()
    } else {
        format!("{owner}::{name}")
    }
}

fn warning(message: String, position: Option<Position>, rule: &'static str) -> TypeWarning {
    TypeWarning {
        message,
        position,
        rule,
    }
}
