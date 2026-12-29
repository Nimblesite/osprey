//! [FLAVOR-DART-DEFINITE-ASSIGNMENT] `Rect r;` holds no value until a later
//! statement gives it one, and Dart rejects a program that could read it
//! before that. When every path visibly assigns the local first, no value is
//! made for it: a class has no value to stand in for a missing one (#865).
//! When some path is unclear, the local starts as null and each read checks it,
//! as Dart checks a `late` local: only a read of a missing value throws.
use super::ast::{DartExpr, DartStmt, DartType, DartVar};
use super::lower::Lowerer;
use osprey_ast::{Expr, Stmt};

/// What `LateInitializationError` says of a read of the local `name` with no value yet.
pub(super) fn unset_message(name: &str) -> String {
    format!("Local '{name}' has not been initialized.")
}

/// `var` with room for having no value yet, when its type has none to start
/// from: `R r;` holds an `R?`, whose reads go through [`Lowerer::checked_read`].
pub(super) fn starts_null(var: &DartVar) -> Option<DartVar> {
    let ty = var.ty.as_ref().filter(|_| var.init.is_none())?;
    let bare = match ty {
        DartType::Named { name, .. } => var.late || !super::nullable::has_default(name),
        DartType::Function { .. } => true,
        DartType::Nullable(_) => false,
    };
    bare.then(|| DartVar {
        ty: Some(DartType::Nullable(Box::new(ty.clone()))),
        ..var.clone()
    })
}

/// The binding that says the local `name` may still have no value, typed as
/// the program declared it. It leaves scope with its block.
fn marker(name: &str) -> String {
    format!("__dart#unset_{name}")
}

fn position(ty: &DartType) -> osprey_ast::Position {
    match ty {
        DartType::Named { pos, .. } | DartType::Function { pos, .. } => *pos,
        DartType::Nullable(inner) => position(inner),
    }
}

impl Lowerer<'_> {
    /// `T x;`, with `rest` still to run in its block.
    pub(super) fn lower_unset(&mut self, var: &DartVar, rest: &[DartStmt], out: &mut Vec<Stmt>) {
        let needs = needs_stand_in(rest, &var.name);
        let unset = starts_null(var).filter(|_| needs);
        if let Some(unset) = &unset {
            self.mark_unset(unset);
        }
        let var = unset.as_ref().unwrap_or(var);
        drop(self.bindings.insert(var.name.clone(), var.ty.clone()));
        out.extend(needs.then(|| self.stand_in(var)));
    }

    /// The local `var` with a value to start from.
    fn stand_in(&mut self, var: &DartVar) -> Stmt {
        let value = self.ctor_default_for_type(var.ty.as_ref(), var.pos);
        let ty = var.ty.as_ref().map(|ty| self.lower_type(ty));
        Stmt::Let {
            name: var.name.clone(),
            mutable: false,
            ty: ty.map(super::synthetic_type),
            value,
            doc: None,
            position: Some(var.pos),
        }
    }

    /// From here on `var`, made by [`starts_null`], may have no value.
    pub(super) fn mark_unset(&mut self, var: &DartVar) {
        let declared = var.ty.as_ref().map(|ty| ty.non_nullable().clone());
        drop(self.bindings.insert(marker(&var.name), declared));
    }

    /// The declared type of the local `name` if it may have no value. A later
    /// local of that name, declared somewhere else, hides it.
    pub(super) fn unset_type(&self, name: &str) -> Option<&DartType> {
        let declared = self.bindings.get(&marker(name))?.as_ref()?;
        let held = match self.bindings.get(name) {
            Some(held) => held.as_ref()?,
            None => &self.local_cell(name)?.ty,
        };
        let nullable = matches!(held, DartType::Nullable(_));
        (nullable && position(held) == position(declared)).then_some(declared)
    }

    /// The local `name` was just given a value: until its block ends, reads
    /// need no check.
    pub(super) fn mark_set(&mut self, name: &str) {
        if let Some(declared) = self.unset_type(name).cloned() {
            drop(self.bindings.insert(name.to_owned(), Some(declared)));
        }
    }

    /// `read` of the local `name`, thrown on if it has no value yet.
    pub(super) fn checked_read(&mut self, name: &str, read: Expr) -> Expr {
        let Some(declared) = self.unset_type(name).cloned() else {
            return read;
        };
        self.raises_null_check = true;
        let ty = Some((self.lower_type(&declared), position(&declared)));
        let message = format!("{}{}", super::faults::LATE, unset_message(name));
        super::nullable::checked_value(read, &message, ty)
    }
}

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

/// A block that declares its own `name` hides the outer one from there on.
fn first_use(stmts: &[DartStmt], name: &str) -> FirstUse {
    stmts
        .iter()
        .take_while(|stmt| !declares(stmt, name))
        .map(|stmt| first_use_in(stmt, name))
        .find(|found| *found != FirstUse::Unused)
        .unwrap_or(FirstUse::Unused)
}

fn declares(stmt: &DartStmt, name: &str) -> bool {
    matches!(stmt, DartStmt::Vars(vars) if vars.iter().any(|var| var.name == name)
        && !vars.iter().any(|var| names(&var.init, name)))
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
