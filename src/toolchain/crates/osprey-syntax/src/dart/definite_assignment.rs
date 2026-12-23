//! [FLAVOR-DART-DEFINITE-ASSIGNMENT] `Rect r;` holds no value until a later
//! statement gives it one, and Dart rejects a program that could read it
//! before that. When every path visibly assigns the local first, no value is
//! made for it: a class has no value to stand in for a missing one (#865).
use super::ast::{DartExpr, DartStmt};

/// What statements do first with a local that has no value yet.
#[derive(Clone, Copy, PartialEq)]
enum FirstUse {
    /// Nothing here names it.
    Unused,
    /// Every path that goes on gives it a value first.
    Assigned,
    /// Some path may read it, or assigns it only sometimes.
    Unclear,
}

/// Whether the local `name`, declared without a value, needs a stand-in: some
/// path through `rest` might read it before assigning it.
pub(super) fn needs_stand_in(rest: &[DartStmt], name: &str) -> bool {
    first_use(rest, name) == FirstUse::Unclear
}

fn first_use(stmts: &[DartStmt], name: &str) -> FirstUse {
    stmts
        .iter()
        .map(|stmt| first_use_in(stmt, name))
        .find(|found| *found != FirstUse::Unused)
        .unwrap_or(FirstUse::Unused)
}

fn first_use_in(stmt: &DartStmt, name: &str) -> FirstUse {
    match stmt {
        DartStmt::Assign {
            name: target,
            op: None,
            value,
            ..
        } if target == name => assigned_from(value, name),
        DartStmt::Expr(
            DartExpr::Assign {
                target,
                op: None,
                value,
                ..
            },
            _,
        ) if matches!(target.as_ref(), DartExpr::Ident(found) if found == name) => {
            assigned_from(value, name)
        }
        DartStmt::Block(inner, _) if names(inner, name) => first_use(inner, name),
        DartStmt::If {
            cond,
            then_branch,
            else_branch: Some(otherwise),
            ..
        } if !names(cond, name) => {
            both_branches(first_use(then_branch, name), first_use(otherwise, name))
        }
        other if names(other, name) => FirstUse::Unclear,
        _ => FirstUse::Unused,
    }
}

fn assigned_from(value: &DartExpr, name: &str) -> FirstUse {
    if names(value, name) {
        FirstUse::Unclear
    } else {
        FirstUse::Assigned
    }
}

/// A branch that leaves without a value carries the local out all the same.
fn both_branches(left: FirstUse, right: FirstUse) -> FirstUse {
    if left == right {
        left
    } else {
        FirstUse::Unclear
    }
}

/// Whether `node` spells `name` anywhere, read or written (conservative).
fn names(node: &impl std::fmt::Debug, name: &str) -> bool {
    format!("{node:?}").contains(&format!("{name:?}"))
}
