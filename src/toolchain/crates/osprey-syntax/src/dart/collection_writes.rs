//! [FLAVOR-DART-COLLECTION-WRITES] A local or top-level `List` or `Map` is a
//! value in Osprey, so an in-place Dart write rebinds the variable: the
//! statement `xs.add(e)` is `xs = [...xs, e]`, `xs.addAll(ys)` is
//! `xs = [...xs, ...ys]` and `xs.clear()` is `xs = <T>[]` (#750), and an
//! index write on a top-level variable reads its cell, updates the copy and
//! writes it back. A loop carries every local such a write names out of each
//! iteration, as it carries an assigned one (#730). A `Map` variable or field
//! rebinds the same way for `clear()`, `remove(k)`, `putIfAbsent(k, f)` and
//! `addAll(other)`.
use super::ast::{
    DartArg, DartExpr, DartFnBody, DartInterpPart, DartParam, DartStmt, DartType, ParamFormal,
};
use super::lower::Lowerer;
use osprey_ast::{Expr, Position, Stmt};

/// The in-place `List` and `Map` mutators rewritten as rebinding assignments.
const MUTATORS: [&str; 5] = ["add", "addAll", "clear", "remove", "putIfAbsent"];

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
    /// `xs.add(e)` and its kin on a `List` local or top-level variable, or
    /// `m.remove(k)` and its kin on a `Map` variable or field, as the
    /// assignment that rebinds it; `None` for any other statement.
    pub(super) fn collection_mutation_as_assign(
        &self,
        expr: &DartExpr,
        pos: Position,
    ) -> Option<DartStmt> {
        let DartExpr::Call { callee, args, .. } = expr else {
            return None;
        };
        let DartExpr::Field { target, field } = callee.as_ref() else {
            return None;
        };
        let DartExpr::Ident(name) = target.as_ref() else {
            return None;
        };
        let value = match self.map_mutation(name, field, args) {
            Some(value) => value,
            None => self.list_mutation(name, field, args, pos)?,
        };
        Some(DartStmt::Assign {
            name: name.clone(),
            op: None,
            value,
            pos,
        })
    }

    /// The rebuilt `Map` a mutator leaves `name` holding.
    fn map_mutation(&self, name: &str, field: &str, args: &[DartArg]) -> Option<DartExpr> {
        let current_type = self
            .expression_type_hint(&DartExpr::Ident(name.to_owned()))
            .map(|t| t.non_nullable().clone())
            .filter(|t| matches!(t, DartType::Named { name, .. } if name == "Map"));
        let _map = current_type.as_ref()?;
        let current = DartExpr::Ident(name.to_owned());
        let call = |function: &str, args: Vec<DartExpr>| DartExpr::Call {
            callee: Box::new(DartExpr::Ident(function.to_owned())),
            type_args: Vec::new(),
            args: args
                .into_iter()
                .map(|value| DartArg { name: None, value })
                .collect(),
            pos: Position::default(),
        };
        // Map keys are stored as their `toString`.
        let key = |k: &DartExpr| DartExpr::Interpolated(vec![DartInterpPart::Expr(k.clone())]);
        match (field, args) {
            ("clear", []) => Some(DartExpr::Map(Vec::new(), current_type)),
            (
                "remove",
                [DartArg {
                    name: None,
                    value: k,
                }],
            ) => Some(call("mapRemove", vec![current, key(k)])),
            (
                "addAll",
                [DartArg {
                    name: None,
                    value: other,
                }],
            ) => Some(call("dartMapAddAll", vec![current, other.clone()])),
            (
                "putIfAbsent",
                [DartArg {
                    name: None,
                    value: k,
                }, DartArg {
                    name: None,
                    value: make,
                }],
            ) => Some(put_if_absent_expr(current, key(k), make)),
            _ => None,
        }
    }

    /// The rebuilt `List` a mutator leaves the `List` local or top-level
    /// variable `name` holding.
    fn list_mutation(
        &self,
        name: &str,
        field: &str,
        args: &[DartArg],
        pos: Position,
    ) -> Option<DartExpr> {
        let list_type = self.list_type_of_variable(name)?;
        let current = DartExpr::Spread {
            value: Box::new(DartExpr::Ident(name.to_owned())),
            null_aware: false,
            pos,
        };
        let items = match (field, args) {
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
        Some(DartExpr::List(items, pos, Some(list_type)))
    }

    /// The type of `name` when it names a `List` local, a `List` local a
    /// closure writes, or a `List` top-level variable kept in a cell.
    fn list_type_of_variable(&self, name: &str) -> Option<DartType> {
        let ty = match self.bindings.get(name) {
            Some(bound) => bound.clone()?,
            None if self.is_mutable_static("", name) => self.top_var_type(name)?,
            None => self.local_cells.get(name)?.1.clone(),
        };
        matches!(&ty, DartType::Named { name, args, .. } if name == "List" && args.len() == 1)
            .then_some(ty)
    }

    /// `name[k] op= v` on a `List` or `Map` kept in a cell, top-level or a
    /// local a closure writes: the cell's collection, updated at `k`,
    /// written back.
    pub(super) fn lower_top_index_assign(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        let DartExpr::Index {
            target: recv,
            index,
            ..
        } = target
        else {
            return None;
        };
        let DartExpr::Ident(name) = recv.as_ref() else {
            return None;
        };
        let (ty, write) = self.cell_writer(name, pos)?;
        let (kind, element) = self.index_kind(&ty)?;
        let read = self.lower_ident(name);
        let copy = "__dart#top_collection";
        let updated = self.indexed_update(kind, copy, index, op, value, element, pos);
        Some(Expr::Block {
            statements: vec![Stmt::Let {
                name: copy.to_owned(),
                mutable: false,
                ty: None,
                value: read,
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(write(updated))),
            position: Some(pos),
        })
    }

    /// The type of the cell `name` and how to write it: a local a closure
    /// writes, or a top-level variable kept in a cell.
    fn cell_writer(&mut self, name: &str, pos: Position) -> Option<(DartType, CellWrite)> {
        if self.bindings.contains_key(name) {
            return None;
        }
        if let Some((effect, ty)) = self.local_cells.get(name).cloned() {
            let at = self.next_synth_pos(pos);
            return Some((
                ty,
                Box::new(move |v| super::state::perform_op(&effect, "set", vec![v], at)),
            ));
        }
        if !self.is_mutable_static("", name) {
            return None;
        }
        let ty = self.top_var_type(name)?;
        let setter = self.top_cell_setter(name);
        Some((
            ty,
            Box::new(move |v| super::lower_forms::positional_call(&setter, vec![v])),
        ))
    }
}

/// Builds the write of a cell from its new value.
type CellWrite = Box<dyn Fn(Expr) -> Expr>;

fn dart_call(function: &str, args: Vec<DartExpr>) -> DartExpr {
    DartExpr::Call {
        callee: Box::new(DartExpr::Ident(function.to_owned())),
        type_args: Vec::new(),
        args: args
            .into_iter()
            .map(|value| DartArg { name: None, value })
            .collect(),
        pos: Position::default(),
    }
}

fn plain_param(name: &str, ty: Option<DartType>) -> DartParam {
    DartParam {
        name: name.to_owned(),
        ty,
        is_named: false,
        is_optional: false,
        formal: ParamFormal::Plain,
        default: None,
    }
}

/// Evaluates `key` and `make` once in argument order before branching on
/// membership, matching Dart's `Map.putIfAbsent` semantics.
fn put_if_absent_expr(current: DartExpr, key: DartExpr, make: &DartExpr) -> DartExpr {
    let key_var = DartExpr::Ident("__dart#pk".to_owned());
    let invoke = DartExpr::Call {
        callee: Box::new(DartExpr::Ident("__dart#pm".to_owned())),
        type_args: Vec::new(),
        args: Vec::new(),
        pos: Position::default(),
    };
    let body = DartExpr::Ternary {
        cond: Box::new(dart_call(
            "mapContains",
            vec![current.clone(), key_var.clone()],
        )),
        then_expr: Box::new(current.clone()),
        else_expr: Box::new(dart_call("mapSet", vec![current, key_var, invoke])),
    };
    let str_ty = DartType::Named {
        name: "String".to_owned(),
        args: Vec::new(),
        pos: Position::default(),
    };
    DartExpr::Call {
        callee: Box::new(DartExpr::Lambda {
            params: vec![
                plain_param("__dart#pk", Some(str_ty)),
                plain_param("__dart#pm", None),
            ],
            body: Box::new(DartFnBody::Expr(body)),
            pos: Position::default(),
        }),
        type_args: Vec::new(),
        args: vec![
            DartArg {
                name: None,
                value: key,
            },
            DartArg {
                name: None,
                value: make.clone(),
            },
        ],
        pos: Position::default(),
    }
}
