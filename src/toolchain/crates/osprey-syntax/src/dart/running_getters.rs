//! The getters whose reading is a call ([FLAVOR-DART-IMPERATIVE]): one that
//! writes, calls or throws, or reads another that does. `c.tick` then runs in
//! its turn among the operands beside it, as `c.tick()` would (#969).
use super::ast::{DartDecl, DartExpr, DartFile, DartFn, DartFnBody, DartStmt};
use super::branch_effects::own_values;
use super::local_slots::direct_children;
use super::write_order::is_call;
use std::collections::BTreeSet;

/// The names of the getters of `files` that run code, found by going over them
/// until a round adds none: one may read another that a later file declares.
pub(super) fn running<'f>(files: impl Iterator<Item = &'f DartFile>) -> BTreeSet<String> {
    let getters: Vec<&DartFn> = files
        .flat_map(|file| &file.decls)
        .flat_map(functions)
        .filter(|function| function.is_getter)
        .collect();
    let mut found = BTreeSet::new();
    loop {
        let more: Vec<String> = getters
            .iter()
            .filter(|getter| !found.contains(&getter.name))
            .filter(|getter| getter.body.as_ref().is_some_and(|body| acts(body, &found)))
            .map(|getter| getter.name.clone())
            .collect();
        if more.is_empty() {
            return found;
        }
        found.extend(more);
    }
}

fn functions(decl: &DartDecl) -> &[DartFn] {
    match decl {
        DartDecl::Class(class) => &class.methods,
        DartDecl::Enum { methods, .. } => methods,
        DartDecl::Function(function) => std::slice::from_ref(function),
        _ => &[],
    }
}

fn acts(body: &DartFnBody, known: &BTreeSet<String>) -> bool {
    match body {
        DartFnBody::Expr(value) => runs(value, known),
        DartFnBody::Block(stmts, _) => stmts.iter().any(|stmt| stmt_acts(stmt, known)),
    }
}

/// Whether `stmt` does more than name and answer values. A loop or an
/// assignment counts, though it may change only what the getter itself holds.
fn stmt_acts(stmt: &DartStmt, known: &BTreeSet<String>) -> bool {
    let each = |stmts: &[DartStmt]| stmts.iter().any(|stmt| stmt_acts(stmt, known));
    let inside = match stmt {
        DartStmt::Vars(_) | DartStmt::Return(..) | DartStmt::Expr(..) => false,
        DartStmt::Block(inner, _) => each(inner),
        DartStmt::If {
            then_branch,
            else_branch,
            ..
        } => each(then_branch) || else_branch.as_deref().is_some_and(each),
        _ => true,
    };
    inside || own_values(stmt).into_iter().any(|value| runs(value, known))
}

fn runs(expr: &DartExpr, known: &BTreeSet<String>) -> bool {
    let itself = match expr {
        DartExpr::Assign { .. } | DartExpr::Throw(_) => true,
        DartExpr::Field { field: name, .. } | DartExpr::Ident(name) => known.contains(name),
        // Making a closure runs none of it.
        DartExpr::Lambda { .. } => return false,
        _ => is_call(expr),
    };
    itself
        || direct_children(expr)
            .into_iter()
            .any(|child| runs(child, known))
}
