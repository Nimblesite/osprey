//! [FLAVOR-DART-LAZY-CELLS] A static or top-level cell runs its initializer
//! once, on first read, as Dart does: the slot holds `T?`, starts `null`, and
//! the getter fills it. The initializer runs inside every cell handler, so
//! one cell's initializer may read another.
use super::ast::{DartDecl, DartExpr, DartFile, DartInterpPart, DartType};
use super::hierarchy::{top_var_inferred_type, written_type};
use super::lower::Lowerer;
use super::lower_forms::{plain_fn, positional_call};
use super::mutable_store::op_decl;
use super::static_cells::{
    static_cell_effect, static_cell_get, static_cell_runner, static_cell_set,
};
use super::token::Comment;
use osprey_ast::{Expr, HandlerArm, Position, Stage, Stmt, TypeExpr};
use std::collections::BTreeSet;

/// The binder the getter reads a filled slot through.
const FILLED: &str = "__dart#cell";
/// The slot as read, before the getter tests it.
const SLOT: &str = "__dart#slot";

/// Whether `expr` is plain data that evaluates the same every time: literals,
/// collections and operators over them. Anything else (a call, a read of
/// another variable) makes its top-level variable a once-only cell.
pub(super) fn is_pure_data(expr: &DartExpr) -> bool {
    match expr {
        DartExpr::Int(_)
        | DartExpr::Float(_)
        | DartExpr::Bool(_)
        | DartExpr::Null
        | DartExpr::Str(_) => true,
        DartExpr::Interpolated(parts) => parts.iter().all(|p| match p {
            DartInterpPart::Expr(e) => is_pure_data(e),
            DartInterpPart::Text(_) => true,
        }),
        DartExpr::List(items, ..) | DartExpr::Record(items) => items.iter().all(is_pure_data),
        DartExpr::NamedRecord(items) => items.iter().all(|(_, e)| is_pure_data(e)),
        DartExpr::Map(pairs, ..) => pairs
            .iter()
            .all(|(k, v)| is_pure_data(k) && is_pure_data(v)),
        DartExpr::Unary { operand, .. } => is_pure_data(operand),
        DartExpr::Binary { left, right, .. } => is_pure_data(left) && is_pure_data(right),
        _ => false,
    }
}

/// The top-level functions with a declared return type and the top-level
/// variables with a known type, so a computed initializer's type is known.
pub(super) struct KnownTypes<'a> {
    functions: BTreeSet<&'a str>,
    variables: BTreeSet<&'a str>,
}

impl<'a> KnownTypes<'a> {
    pub(super) fn of(files: &[(&'a DartFile, &[Comment])]) -> Self {
        let decls = || files.iter().flat_map(|(f, _)| &f.decls);
        let functions = decls()
            .filter_map(|d| match d {
                DartDecl::Function(f) if f.return_type.is_some() => Some(f.name.as_str()),
                _ => None,
            })
            .collect();
        let variables = decls()
            .filter_map(|d| match d {
                DartDecl::Var(v) if top_var_inferred_type(v).is_some() => Some(v.name.as_str()),
                _ => None,
            })
            .collect();
        Self {
            functions,
            variables,
        }
    }

    /// Whether a variable declared `ty` and initialized by `init` is a
    /// once-only cell: computed by more than plain data, with a known type.
    pub(super) fn once(&self, ty: Option<&DartType>, init: Option<&DartExpr>) -> bool {
        let Some(init) = init.filter(|e| !is_pure_data(e)) else {
            return false;
        };
        ty.is_some() || written_type(init, Position::default()).is_some() || self.types(init)
    }

    fn types(&self, init: &DartExpr) -> bool {
        match init {
            DartExpr::Call { callee, .. } => {
                matches!(callee.as_ref(), DartExpr::Ident(f) if self.functions.contains(f.as_str()))
            }
            DartExpr::Ident(name) => self.variables.contains(name.as_str()),
            _ => false,
        }
    }
}

impl Lowerer<'_> {
    /// The getter comes first, so it leads the declarations sharing the
    /// source position and carries the source documentation.
    pub(super) fn lower_mutable_cell(
        &mut self,
        class: &str,
        name: &str,
        field_ty: Option<&DartType>,
        init_expr: Option<&DartExpr>,
        pos: Position,
        out: &mut Vec<Stmt>,
    ) {
        let known = field_ty
            .cloned()
            .or_else(|| init_expr.and_then(|e| self.expression_type_hint(e)));
        let slot = known.clone().map(|t| DartType::Nullable(Box::new(t)));
        let ty = known
            .as_ref()
            .map_or_else(|| TypeExpr::named("any"), |t| self.lower_type(t));
        let slot_str = slot
            .as_ref()
            .map_or_else(|| "Option<any>".to_owned(), |t| self.type_string(t));
        let slot_ty = slot
            .as_ref()
            .map(|t| super::synthetic_type(self.lower_type(t)));
        let eff = static_cell_effect(class, name);
        let init = init_expr.map_or_else(super::nullable::null_expr, |e| {
            self.lower_typed_value(e, known.as_ref())
        });
        let (get_pos, fill_pos, set_pos, handler_pos) = (
            self.next_synth_pos(pos),
            self.next_synth_pos(pos),
            self.next_synth_pos(pos),
            self.next_synth_pos(pos),
        );
        out.push(plain_fn(
            static_cell_get(class, name),
            Vec::new(),
            Vec::new(),
            Some(super::synthetic_type(ty.clone())),
            lazy_read(&eff, init, get_pos, fill_pos),
            Some(pos),
        ));
        out.push(cell_effect(&eff, &slot_str, pos));
        out.push(plain_fn(
            static_cell_set(class, name),
            Vec::new(),
            vec![super::lower_forms::param("value", Some(ty))],
            Some(TypeExpr::named("Unit")),
            fill(&eff, Expr::Identifier("value".to_owned()), set_pos),
            Some(pos),
        ));
        out.extend(super::kept_cells::kept_decls(
            &eff,
            &slot_str,
            slot_ty.clone(),
            pos,
            std::array::from_fn(|_| self.next_synth_pos(pos)),
        ));
        out.push(runner_fn(class, name, eff, slot_ty, pos, handler_pos));
    }
}

fn cell_effect(eff: &str, slot: &str, pos: Position) -> Stmt {
    Stmt::Effect {
        stage: Stage::Dynamic,
        name: eff.to_owned(),
        type_params: Vec::new(),
        operations: vec![
            op_decl("get", Vec::new(), slot, pos),
            op_decl("set", vec![("value", slot)], "Unit", pos),
        ],
        doc: None,
        position: Some(pos),
    }
}

/// `set(Some(value))`.
fn fill(eff: &str, value: Expr, pos: Position) -> Expr {
    let some = super::nullable::some_expr(value);
    super::state::perform_op(eff, "set", vec![some], pos)
}

/// The slot's value, or the initializer's, stored on first read.
fn lazy_read(eff: &str, init: Expr, pos: Position, fill_pos: Position) -> Expr {
    let filled = Expr::Identifier(FILLED.to_owned());
    let first = Expr::Block {
        statements: vec![
            super::lower_forms::let_stmt(FILLED, init, Some(pos)),
            Stmt::Expr {
                value: fill(eff, filled.clone(), fill_pos),
                doc: None,
                position: Some(pos),
            },
        ],
        value: Some(Box::new(filled.clone())),
        position: Some(pos),
    };
    let current = super::state::perform_op(eff, "get", Vec::new(), pos);
    Expr::Block {
        statements: vec![super::lower_forms::let_stmt(SLOT, current, Some(pos))],
        value: Some(Box::new(super::nullable::match_some(
            Expr::Identifier(SLOT.to_owned()),
            FILLED,
            filled,
            first,
        ))),
        position: Some(pos),
    }
}

fn runner_fn(
    class: &str,
    field_name: &str,
    eff: String,
    slot_ty: Option<TypeExpr>,
    pos: Position,
    handler_pos: Position,
) -> Stmt {
    let set_body = Expr::Block {
        statements: vec![Stmt::Assignment {
            name: "cell".to_owned(),
            value: Expr::Identifier("next".to_owned()),
            position: Some(pos),
        }],
        value: Some(Box::new(super::lower_expr::unit_expr())),
        position: Some(pos),
    };
    let arm = |operation: &str, params: Vec<String>, body| HandlerArm {
        operation: operation.to_owned(),
        params,
        body,
        position: Some(pos),
    };
    let handler = Expr::Handler {
        stage: Stage::Dynamic,
        effect: eff,
        arms: vec![
            arm("get", Vec::new(), Expr::Identifier("cell".to_owned())),
            arm("set", vec!["next".to_owned()], set_body),
        ],
        return_clause: None,
        finally: None,
        body: Box::new(positional_call("work", Vec::new())),
        position: Some(handler_pos),
    };
    super::mutable_store::runner_fn(
        static_cell_runner(class, field_name),
        Expr::Block {
            statements: vec![Stmt::Let {
                name: "cell".to_owned(),
                mutable: true,
                ty: slot_ty,
                value: super::nullable::null_expr(),
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(handler)),
            position: Some(pos),
        },
        pos,
    )
}
