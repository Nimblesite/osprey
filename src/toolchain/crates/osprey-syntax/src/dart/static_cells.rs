//! [FLAVOR-DART-STATIC-CELLS] Mutable static class fields backed by a single-slot
//! Osprey algebraic effect (`C_f_Cell`), with getter `C_f_get`, setter `C_f_set`,
//! and entry handler `C_f_Cell_run` installed alongside mutable-class stores.
use super::ast::{DartClass, DartDecl, DartExpr, DartField, DartFile, DartFnBody, DartStmt};
use super::lower::Lowerer;
use super::mutable_store::op_decl;
use super::token::Comment;
use osprey_ast::{Expr, HandlerArm, Position, Stage, Stmt, TypeExpr};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn static_cell_effect(class: &str, field: &str) -> String {
    format!("{class}_{field}_Cell")
}

pub(super) fn static_cell_get(class: &str, field: &str) -> String {
    format!("{class}_{field}_get")
}

pub(super) fn static_cell_set(class: &str, field: &str) -> String {
    format!("{class}_{field}_set")
}

pub(super) fn static_cell_runner(class: &str, field: &str) -> String {
    format!("{class}_{field}_Cell_run")
}

/// Discover `(class, field)` pairs for static fields mutated anywhere in the project.
pub(super) fn collect_mutable_statics(
    files: &[(&DartFile, &[Comment])],
    classes: &BTreeMap<String, (usize, DartClass)>,
) -> BTreeSet<(String, String)> {
    let mut found = BTreeSet::new();
    for (file, _) in files {
        for decl in &file.decls {
            match decl {
                DartDecl::Class(class) => {
                    let owner = Some(class.name.as_str());
                    for ctor in &class.constructors {
                        for init in &ctor.initializers {
                            scan_expr(owner, init, classes, &mut found);
                        }
                        if let Some(body) = &ctor.body {
                            scan_body(owner, body, classes, &mut found);
                        }
                    }
                    for method in &class.methods {
                        if let Some(body) = &method.body {
                            scan_body(owner, body, classes, &mut found);
                        }
                    }
                }
                DartDecl::Function(func) => {
                    if let Some(body) = &func.body {
                        scan_body(None, body, classes, &mut found);
                    }
                }
                DartDecl::Var(var) => {
                    if let Some(init) = &var.init {
                        scan_expr(None, init, classes, &mut found);
                    }
                }
                _ => {}
            }
        }
    }
    found
}

fn record_static_field(
    cls: &str,
    field: &str,
    classes: &BTreeMap<String, (usize, DartClass)>,
    found: &mut BTreeSet<(String, String)>,
) {
    if classes.get(cls).is_some_and(|(_, c)| {
        c.fields
            .iter()
            .any(|f| f.is_static && !f.is_final && f.name == field)
    }) {
        let _ = found.insert((cls.to_owned(), field.to_owned()));
    }
}

fn record_unqualified_static(
    owner: Option<&str>,
    field: &str,
    classes: &BTreeMap<String, (usize, DartClass)>,
    found: &mut BTreeSet<(String, String)>,
) {
    let Some(cls) = owner else { return };
    if classes
        .get(cls)
        .is_some_and(|(_, c)| c.fields.iter().any(|f| !f.is_static && f.name == field))
    {
        return;
    }
    record_static_field(cls, field, classes, found);
}

fn record_if_static(
    owner: Option<&str>,
    target: &DartExpr,
    classes: &BTreeMap<String, (usize, DartClass)>,
    found: &mut BTreeSet<(String, String)>,
) {
    match target {
        DartExpr::Field {
            target: recv,
            field,
        } => {
            if let DartExpr::Ident(cls) = recv.as_ref() {
                record_static_field(cls, field, classes, found);
            }
        }
        DartExpr::Ident(field) => record_unqualified_static(owner, field, classes, found),
        _ => {}
    }
}

fn scan_body(
    owner: Option<&str>,
    body: &DartFnBody,
    classes: &BTreeMap<String, (usize, DartClass)>,
    found: &mut BTreeSet<(String, String)>,
) {
    match body {
        DartFnBody::Expr(expr) => scan_expr(owner, expr, classes, found),
        DartFnBody::Block(stmts, _) => {
            for stmt in stmts {
                scan_stmt(owner, stmt, classes, found);
            }
        }
    }
}

fn scan_stmt(
    owner: Option<&str>,
    stmt: &DartStmt,
    classes: &BTreeMap<String, (usize, DartClass)>,
    found: &mut BTreeSet<(String, String)>,
) {
    match stmt {
        DartStmt::MemberAssign { target, value, .. } => {
            record_if_static(owner, target, classes, found);
            scan_expr(owner, target, classes, found);
            scan_expr(owner, value, classes, found);
        }
        DartStmt::Assign { name, value, .. } => {
            record_unqualified_static(owner, name, classes, found);
            scan_expr(owner, value, classes, found);
        }
        DartStmt::Vars(vars) => {
            for var in vars {
                if let Some(init) = &var.init {
                    scan_expr(owner, init, classes, found);
                }
            }
        }
        DartStmt::Expr(value, _)
        | DartStmt::Return(Some(value), _)
        | DartStmt::Assert {
            condition: value, ..
        } => scan_expr(owner, value, classes, found),
        DartStmt::If { cond, .. } => scan_expr(owner, cond, classes, found),
        DartStmt::Switch { scrutinee, .. } => scan_expr(owner, scrutinee, classes, found),
        DartStmt::ForIn(each) => scan_expr(owner, &each.iterable, classes, found),
        _ => {}
    }
    for nested in stmt.nested_statements() {
        scan_stmt(owner, nested, classes, found);
    }
}

fn scan_expr(
    owner: Option<&str>,
    expr: &DartExpr,
    classes: &BTreeMap<String, (usize, DartClass)>,
    found: &mut BTreeSet<(String, String)>,
) {
    match expr {
        DartExpr::Assign { target, value, .. } => {
            record_if_static(owner, target, classes, found);
            scan_expr(owner, target, classes, found);
            scan_expr(owner, value, classes, found);
        }
        DartExpr::Call { callee, args, .. } => {
            scan_expr(owner, callee, classes, found);
            for arg in args {
                scan_expr(owner, &arg.value, classes, found);
            }
        }
        DartExpr::Lambda { body, .. } => scan_body(owner, body, classes, found),
        DartExpr::Binary { left, right, .. } => {
            scan_expr(owner, left, classes, found);
            scan_expr(owner, right, classes, found);
        }
        DartExpr::Ternary {
            cond,
            then_expr,
            else_expr,
        } => {
            scan_expr(owner, cond, classes, found);
            scan_expr(owner, then_expr, classes, found);
            scan_expr(owner, else_expr, classes, found);
        }
        DartExpr::Field { target, .. }
        | DartExpr::Unary {
            operand: target, ..
        }
        | DartExpr::NullCheck(target, _)
        | DartExpr::Throw(target)
        | DartExpr::Cast { expr: target, .. }
        | DartExpr::Is { expr: target, .. } => scan_expr(owner, target, classes, found),
        DartExpr::Index { target, index, .. } => {
            scan_expr(owner, target, classes, found);
            scan_expr(owner, index, classes, found);
        }
        DartExpr::List(items, _, _) | DartExpr::Record(items) => {
            for item in items {
                scan_expr(owner, item, classes, found);
            }
        }
        _ => {}
    }
}

impl Lowerer<'_> {
    pub(super) fn is_mutable_static(&self, class: &str, field: &str) -> bool {
        self.project.is_some_and(|p| {
            p.mutable_statics
                .contains(&(class.to_owned(), field.to_owned()))
        })
    }

    pub(super) fn lower_mutable_static_field(
        &mut self,
        class: &str,
        field: &DartField,
        out: &mut Vec<Stmt>,
    ) {
        let Some(init_expr) = &field.init else {
            return;
        };
        let ty_str = field
            .ty
            .as_ref()
            .map_or_else(|| "any".to_owned(), |t| self.type_string(t));
        let ty = field
            .ty
            .as_ref()
            .map_or_else(|| TypeExpr::named("any"), |t| self.lower_type(t));
        let eff = static_cell_effect(class, &field.name);
        let init = self.lower_expr(init_expr);
        let pos = field.pos;
        let get_pos = self.next_synth_pos(pos);
        let set_pos = self.next_synth_pos(pos);
        let handler_pos = self.next_synth_pos(pos);
        out.push(Stmt::Effect {
            stage: Stage::Dynamic,
            name: eff.clone(),
            type_params: Vec::new(),
            operations: vec![
                op_decl("get", Vec::new(), &ty_str, pos),
                op_decl("set", vec![("value", &ty_str)], "Unit", pos),
            ],
            doc: None,
            position: Some(pos),
        });
        out.push(Stmt::Function {
            name: static_cell_get(class, &field.name),
            type_params: Vec::new(),
            parameters: Vec::new(),
            return_type: Some(super::synthetic_type(ty.clone())),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body: super::state::perform_op(&eff, "get", Vec::new(), get_pos),
            doc: None,
            position: Some(pos),
        });
        out.push(super::lower_forms::plain_fn(
            static_cell_set(class, &field.name),
            Vec::new(),
            vec![super::lower_forms::param("value", Some(ty))],
            Some(TypeExpr::named("Unit")),
            super::state::perform_op(
                &eff,
                "set",
                vec![Expr::Identifier("value".to_owned())],
                set_pos,
            ),
            Some(pos),
        ));
        out.push(static_cell_runner_fn(
            class,
            &field.name,
            eff,
            init,
            pos,
            handler_pos,
        ));
    }

    pub(super) fn lower_static_cell_read(&mut self, class: &str, field: &str) -> Option<Expr> {
        if !self.is_mutable_static(class, field) {
            return None;
        }
        let getter = static_cell_get(class, field);
        self.record_mutable_import(class, &getter);
        Some(Expr::Call {
            function: Box::new(Expr::Identifier(getter)),
            arguments: Vec::new(),
            named_arguments: Vec::new(),
        })
    }

    fn resolve_static_target(&self, target: &DartExpr) -> Option<(String, String)> {
        match target {
            DartExpr::Field {
                target: owner,
                field,
            } => {
                let DartExpr::Ident(cls) = owner.as_ref() else {
                    return None;
                };
                (!self.bindings.contains_key(cls)
                    && self.project.is_some_and(|p| p.classes.contains_key(cls)))
                .then(|| (cls.clone(), field.clone()))
            }
            DartExpr::Ident(field) => {
                if self.bindings.contains_key(field) || self.current_fields.contains(field) {
                    return None;
                }
                let class = self.class_scope?;
                let is_static = class.fields.iter().any(|f| f.is_static && f.name == *field)
                    || self.has_static_setter(&class.name, field);
                is_static.then(|| (class.name.clone(), field.clone()))
            }
            _ => None,
        }
    }

    fn has_static_setter(&self, class: &str, field: &str) -> bool {
        let setter_name = format!("set_{field}");
        self.project
            .and_then(|p| p.classes.get(class))
            .is_some_and(|(_, cls)| {
                cls.methods
                    .iter()
                    .any(|m| m.is_static && m.is_setter && m.name == setter_name)
            })
    }

    fn emit_setter_assign(
        &mut self,
        read: Option<Expr>,
        setter: &str,
        value: &DartExpr,
        mode: AssignMode<'_>,
        pos: Position,
    ) -> Expr {
        let rhs = self.lower_expr(value);
        let call_setter = |arg: Expr| Expr::Call {
            function: Box::new(Expr::Identifier(setter.to_owned())),
            arguments: vec![arg],
            named_arguments: Vec::new(),
        };
        if mode.op.is_none() && !mode.as_expr {
            return call_setter(rhs);
        }
        let old = "__dart#static_old";
        let next = "__dart#static_next";
        let mut stmts = Vec::new();
        let next_expr = if let (Some(bin_op), Some(read_expr)) = (mode.op, read) {
            stmts.push(let_imm(old, read_expr, pos));
            let value_hint = self.expression_type_hint(value);
            super::lower_forms::apply_compound_op(
                bin_op,
                None,
                value_hint.as_ref(),
                Expr::Identifier(old.to_owned()),
                rhs,
                pos,
            )
        } else {
            rhs
        };
        stmts.push(let_imm(next, next_expr, pos));
        stmts.push(Stmt::Expr {
            value: call_setter(Expr::Identifier(next.to_owned())),
            doc: None,
            position: Some(pos),
        });
        let result = if mode.postfix && mode.op.is_some() {
            Expr::Identifier(old.to_owned())
        } else {
            Expr::Identifier(next.to_owned())
        };
        Expr::Block {
            statements: stmts,
            value: mode.as_expr.then(|| Box::new(result)),
            position: Some(pos),
        }
    }

    pub(super) fn lower_static_cell_assign(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        postfix: bool,
        as_expr: bool,
        pos: Position,
    ) -> Option<Expr> {
        let mode = AssignMode {
            op,
            postfix,
            as_expr,
        };
        let (class, field) = self.resolve_static_target(target)?;
        if self.is_mutable_static(&class, &field) {
            let getter = static_cell_get(&class, &field);
            let setter = static_cell_set(&class, &field);
            self.record_mutable_import(&class, &getter);
            self.record_mutable_import(&class, &setter);
            let read = op.map(|_| Expr::Call {
                function: Box::new(Expr::Identifier(getter)),
                arguments: Vec::new(),
                named_arguments: Vec::new(),
            });
            return Some(self.emit_setter_assign(read, &setter, value, mode, pos));
        }
        if self.has_static_setter(&class, &field) {
            let read = op.map(|_| self.lower_static_member_reference(&class, &field));
            let setter = format!("{class}_set_{field}");
            return Some(self.emit_setter_assign(read, &setter, value, mode, pos));
        }
        None
    }

    pub(super) fn lower_top_setter_assign(
        &mut self,
        name: &str,
        op: Option<&str>,
        value: &DartExpr,
        postfix: bool,
        as_expr: bool,
        pos: Position,
    ) -> Option<Expr> {
        if self.bindings.contains_key(name)
            || !self.project.is_some_and(|p| p.top_setters.contains(name))
        {
            return None;
        }
        let read = op.map(|_| self.lower_ident(name));
        let setter = format!("set_{name}");
        let mode = AssignMode {
            op,
            postfix,
            as_expr,
        };
        Some(self.emit_setter_assign(read, &setter, value, mode, pos))
    }
}

#[derive(Clone, Copy)]
struct AssignMode<'a> {
    op: Option<&'a str>,
    postfix: bool,
    as_expr: bool,
}

fn let_imm(name: &str, value: Expr, pos: Position) -> Stmt {
    super::lower_forms::let_stmt(name, value, Some(pos))
}

fn static_cell_runner_fn(
    class: &str,
    field_name: &str,
    eff: String,
    init: Expr,
    pos: Position,
    handler_pos: Position,
) -> Stmt {
    super::lower_forms::plain_fn(
        static_cell_runner(class, field_name),
        Vec::new(),
        vec![super::lower_forms::param(
            "work",
            Some(TypeExpr::named("() -> Unit")),
        )],
        Some(TypeExpr::named("Unit")),
        Expr::Block {
            statements: vec![Stmt::Let {
                name: "cell".to_owned(),
                mutable: true,
                ty: None,
                value: init,
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(Expr::Handler {
                stage: Stage::Dynamic,
                effect: eff,
                arms: vec![
                    HandlerArm {
                        operation: "get".to_owned(),
                        params: Vec::new(),
                        body: Expr::Identifier("cell".to_owned()),
                        position: Some(pos),
                    },
                    HandlerArm {
                        operation: "set".to_owned(),
                        params: vec!["next".to_owned()],
                        body: Expr::Block {
                            statements: vec![Stmt::Assignment {
                                name: "cell".to_owned(),
                                value: Expr::Identifier("next".to_owned()),
                                position: Some(pos),
                            }],
                            value: Some(Box::new(super::lower_expr::unit_expr())),
                            position: Some(pos),
                        },
                        position: Some(pos),
                    },
                ],
                return_clause: None,
                finally: None,
                body: Box::new(Expr::Call {
                    function: Box::new(Expr::Identifier("work".to_owned())),
                    arguments: Vec::new(),
                    named_arguments: Vec::new(),
                }),
                position: Some(handler_pos),
            })),
            position: Some(pos),
        },
        Some(pos),
    )
}
