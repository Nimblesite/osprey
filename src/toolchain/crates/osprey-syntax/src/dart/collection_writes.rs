//! [FLAVOR-DART-COLLECTION-WRITES] A local or top-level `List` or `Map` is a
//! value in Osprey, so an in-place Dart write rebinds the variable: the
//! statement `xs.add(e)` is `xs = [...xs, e]`, `xs.addAll(ys)` is
//! `xs = [...xs, ...ys]` and `xs.clear()` is `xs = <T>[]` (#750), and an
//! index write on a top-level variable reads its cell, updates the copy and
//! writes it back. A loop carries every local such a write names out of each
//! iteration, as it carries an assigned one (#730).
use super::ast::{DartArg, DartExpr, DartStmt, DartType};
use super::lower::Lowerer;
use osprey_ast::{Expr, Position, Stmt};

/// The in-place `List` mutators rewritten as rebinding assignments.
const MUTATORS: [&str; 3] = ["add", "addAll", "clear"];

/// The variable a statement mutates in place: `name[k] op= v`, or
/// `name.add(…)` / `addAll(…)` / `clear()`.
pub(super) fn mutated_in_place(stmt: &DartStmt) -> Option<&str> {
    match stmt {
        DartStmt::MemberAssign {
            target: DartExpr::Index { target, .. },
            ..
        } => match target.as_ref() {
            DartExpr::Ident(name) => Some(name),
            _ => None,
        },
        DartStmt::Expr(DartExpr::Call { callee, .. }, _) => match callee.as_ref() {
            DartExpr::Field { target, field } if MUTATORS.contains(&field.as_str()) => {
                match target.as_ref() {
                    DartExpr::Ident(name) => Some(name),
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    }
}

impl Lowerer<'_> {
    /// `xs.add(e)` and its kin on a `List` local or top-level variable as the
    /// assignment that rebinds `xs`, or `None` for any other statement.
    pub(super) fn list_mutation_as_assign(&self, expr: &DartExpr, pos: Position) -> Option<DartStmt> {
        let DartExpr::Call { callee, args, .. } = expr else {
            return None;
        };
        let DartExpr::Field { target, field } = callee.as_ref() else {
            return None;
        };
        let DartExpr::Ident(name) = target.as_ref() else {
            return None;
        };
        let list_type = self.list_type_of_variable(name)?;
        let current = DartExpr::Spread {
            value: Box::new(DartExpr::Ident(name.clone())),
            null_aware: false,
            pos,
        };
        let items = match (field.as_str(), args.as_slice()) {
            ("add", [DartArg { name: None, value }]) => vec![current, value.clone()],
            ("addAll", [DartArg { name: None, value }]) => vec![
                current,
                DartExpr::Spread {
                    value: Box::new(value.clone()),
                    null_aware: false,
                    pos,
                },
            ],
            ("clear", []) => Vec::new(),
            _ => return None,
        };
        Some(DartStmt::Assign {
            name: name.clone(),
            op: None,
            value: DartExpr::List(items, pos, Some(list_type)),
            pos,
        })
    }

    /// The type of `name` when it names a `List` local, or a `List` top-level
    /// variable kept in a cell.
    fn list_type_of_variable(&self, name: &str) -> Option<DartType> {
        let ty = match self.bindings.get(name) {
            Some(bound) => bound.clone()?,
            None if self.is_mutable_static("", name) => self.top_var_type(name)?,
            None => return None,
        };
        matches!(&ty, DartType::Named { name, args, .. } if name == "List" && args.len() == 1)
            .then_some(ty)
    }

    /// `name[k] op= v` on a top-level `List` or `Map` kept in a cell: the
    /// cell's collection, updated at `k`, written back.
    pub(super) fn lower_top_index_assign(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        let DartExpr::Index { target: recv, index, .. } = target else {
            return None;
        };
        let DartExpr::Ident(name) = recv.as_ref() else {
            return None;
        };
        if self.bindings.contains_key(name) || !self.is_mutable_static("", name) {
            return None;
        }
        let ty = self.top_var_type(name)?;
        let (kind, element) = self.index_kind(&ty)?;
        let read = self.lower_ident(name);
        let copy = "__dart#top_collection";
        let updated = self.indexed_update(kind, copy, index, op, value, element, pos);
        let setter = self.top_cell_setter(name);
        Some(Expr::Block {
            statements: vec![Stmt::Let {
                name: copy.to_owned(),
                mutable: false,
                ty: None,
                value: read,
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(super::lower_forms::positional_call(&setter, vec![updated]))),
            position: Some(pos),
        })
    }
}
