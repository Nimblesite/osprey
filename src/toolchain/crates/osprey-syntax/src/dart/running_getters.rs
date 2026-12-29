//! The getters whose reading is a call ([FLAVOR-DART-IMPERATIVE]): one that
//! writes, calls or throws, or reads another that does. `c.tick` then runs in
//! its turn among the operands beside it, as `c.tick()` would (#969).
use super::ast::{DartDecl, DartExpr, DartFile, DartFn, DartFnBody, DartStmt};
use super::branch_effects::own_values;
use super::lazy_code::Shows;
use super::local_slots::direct_children;
use super::write_order::is_call;
use std::collections::BTreeSet;

/// What is known so far to run code.
struct Known<'k> {
    getters: &'k BTreeSet<String>,
    shows: &'k Shows,
}

/// The names of the getters of `files` that run code, found by going over them
/// until a round adds none: one may read another that a later file declares.
pub(super) fn running<'f>(
    files: impl Iterator<Item = &'f DartFile>,
    shows: &Shows,
) -> BTreeSet<String> {
    let all = files.flat_map(|file| &file.decls).flat_map(functions);
    let getters: Vec<&DartFn> = all.filter(|function| function.is_getter).collect();
    let mut found = BTreeSet::new();
    let mut before = None;
    while before != Some(found.len()) {
        before = Some(found.len());
        let more = also_running(&getters, &found, shows);
        found.extend(more);
    }
    found
}

/// The names of those of `getters` that run code, where the ones named in
/// `found` do.
fn also_running(getters: &[&DartFn], found: &BTreeSet<String>, shows: &Shows) -> Vec<String> {
    let known = Known {
        getters: found,
        shows,
    };
    let run = |getter: &&&DartFn| getter.body.as_ref().is_some_and(|body| acts(body, &known));
    let run = getters.iter().filter(run);
    run.map(|getter| getter.name.clone()).collect()
}

fn functions(decl: &DartDecl) -> &[DartFn] {
    match decl {
        DartDecl::Class(class) => &class.methods,
        DartDecl::Enum { methods, .. } => methods,
        DartDecl::Function(function) => std::slice::from_ref(function),
        _ => &[],
    }
}

fn acts(body: &DartFnBody, known: &Known<'_>) -> bool {
    match body {
        DartFnBody::Expr(value) => runs(value, known),
        DartFnBody::Block(stmts, _) => stmts.iter().any(|stmt| stmt_acts(stmt, known)),
    }
}

/// Whether `stmt` does more than name and answer values. A loop or an
/// assignment counts, though it may change only what the getter itself holds.
fn stmt_acts(stmt: &DartStmt, known: &Known<'_>) -> bool {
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

fn runs(expr: &DartExpr, known: &Known<'_>) -> bool {
    let itself = match expr {
        DartExpr::Assign { .. } | DartExpr::Throw(_) => true,
        DartExpr::Field { field: name, .. } | DartExpr::Ident(name) => known.getters.contains(name),
        // Making a closure runs none of it.
        DartExpr::Lambda { .. } => return false,
        _ => is_call(expr),
    };
    itself
        || known.shows.implies(&known.shows.operators.in_expr(expr))
        || direct_children(expr)
            .into_iter()
            .any(|child| runs(child, known))
}
