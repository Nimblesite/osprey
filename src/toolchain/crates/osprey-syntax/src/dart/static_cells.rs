//! [FLAVOR-DART-STATIC-CELLS] Mutable static class fields backed by a single-slot
//! Osprey algebraic effect (`C_f_Cell`), with getter `C_f_get`, setter `C_f_set`,
//! and entry handler `C_f_run` installed alongside mutable-class stores.
use super::ast::{DartClass, DartDecl, DartExpr, DartField, DartFile, DartFnBody, DartStmt};
use super::lower::Lowerer;
use super::mutable_store::op_decl;
use super::token::Comment;
use osprey_ast::{Expr, HandlerArm, Parameter, Position, Stage, Stmt, TypeExpr};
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
    format!("{class}_{field}_run")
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
                    for ctor in &class.constructors {
                        for init in &ctor.initializers {
                            scan_expr(init, classes, &mut found);
                        }
                        if let Some(body) = &ctor.body {
                            scan_body(body, classes, &mut found);
                        }
                    }
                    for method in &class.methods {
                        if let Some(body) = &method.body {
                            scan_body(body, classes, &mut found);
                        }
                    }
                }
                DartDecl::Function(func) => {
                    if let Some(body) = &func.body {
                        scan_body(body, classes, &mut found);
                    }
                }
                DartDecl::Var(var) => {
                    if let Some(init) = &var.init {
                        scan_expr(init, classes, &mut found);
                    }
                }
                _ => {}
            }
        }
    }
    found
}

fn record_if_static(
    target: &DartExpr,
    classes: &BTreeMap<String, (usize, DartClass)>,
    found: &mut BTreeSet<(String, String)>,
) {
    let DartExpr::Field {
        target: owner,
        field,
    } = target
    else {
        return;
    };
    let DartExpr::Ident(cls) = owner.as_ref() else {
        return;
    };
    if classes
        .get(cls)
        .is_some_and(|(_, c)| c.fields.iter().any(|f| f.is_static && f.name == *field))
    {
        let _ = found.insert((cls.clone(), field.clone()));
    }
}

fn scan_body(
    body: &DartFnBody,
    classes: &BTreeMap<String, (usize, DartClass)>,
    found: &mut BTreeSet<(String, String)>,
) {
    match body {
        DartFnBody::Expr(expr) => scan_expr(expr, classes, found),
        DartFnBody::Block(stmts, _) => {
            for stmt in stmts {
                scan_stmt(stmt, classes, found);
            }
        }
    }
}

fn scan_stmt(
    stmt: &DartStmt,
    classes: &BTreeMap<String, (usize, DartClass)>,
    found: &mut BTreeSet<(String, String)>,
) {
    match stmt {
        DartStmt::MemberAssign { target, value, .. } => {
            record_if_static(target, classes, found);
            scan_expr(target, classes, found);
            scan_expr(value, classes, found);
        }
        DartStmt::Vars(vars) => {
            for var in vars {
                if let Some(init) = &var.init {
                    scan_expr(init, classes, found);
                }
            }
        }
        DartStmt::Assign { value, .. }
        | DartStmt::Expr(value, _)
        | DartStmt::Return(Some(value), _)
        | DartStmt::Assert {
            condition: value, ..
        } => scan_expr(value, classes, found),
        DartStmt::If { cond, .. } => scan_expr(cond, classes, found),
        DartStmt::Switch { scrutinee, .. } => scan_expr(scrutinee, classes, found),
        DartStmt::ForIn(each) => scan_expr(&each.iterable, classes, found),
        _ => {}
    }
    for nested in stmt.nested_statements() {
        scan_stmt(nested, classes, found);
    }
}

fn scan_expr(
    expr: &DartExpr,
    classes: &BTreeMap<String, (usize, DartClass)>,
    found: &mut BTreeSet<(String, String)>,
) {
    match expr {
        DartExpr::Assign { target, value, .. } => {
            record_if_static(target, classes, found);
            scan_expr(target, classes, found);
            scan_expr(value, classes, found);
        }
        DartExpr::Call { callee, args, .. } => {
            scan_expr(callee, classes, found);
            for arg in args {
                scan_expr(&arg.value, classes, found);
            }
        }
        DartExpr::Lambda { body, .. } => scan_body(body, classes, found),
        DartExpr::Binary { left, right, .. } => {
            scan_expr(left, classes, found);
            scan_expr(right, classes, found);
        }
        DartExpr::Ternary {
            cond,
            then_expr,
            else_expr,
        } => {
            scan_expr(cond, classes, found);
            scan_expr(then_expr, classes, found);
            scan_expr(else_expr, classes, found);
        }
        DartExpr::Field { target, .. }
        | DartExpr::Unary {
            operand: target, ..
        }
        | DartExpr::NullCheck(target, _)
        | DartExpr::Throw(target)
        | DartExpr::Cast { expr: target, .. }
        | DartExpr::Is { expr: target, .. } => scan_expr(target, classes, found),
        DartExpr::Index { target, index, .. } => {
            scan_expr(target, classes, found);
            scan_expr(index, classes, found);
        }
        DartExpr::List(items, _, _) | DartExpr::Record(items) => {
            for item in items {
                scan_expr(item, classes, found);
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
            return_type: Some(ty.clone()),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body: super::state::perform_op(&eff, "get", Vec::new(), get_pos),
            doc: None,
            position: Some(pos),
        });
        out.push(Stmt::Function {
            name: static_cell_set(class, &field.name),
            type_params: Vec::new(),
            parameters: vec![Parameter {
                name: "value".to_owned(),
                ty: Some(ty),
                inline_constraint: false,
            }],
            return_type: Some(TypeExpr::named("Unit")),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body: super::state::perform_op(
                &eff,
                "set",
                vec![Expr::Identifier("value".to_owned())],
                set_pos,
            ),
            doc: None,
            position: Some(pos),
        });
        out.push(Stmt::Function {
            name: static_cell_runner(class, &field.name),
            type_params: Vec::new(),
            parameters: vec![Parameter {
                name: "work".to_owned(),
                ty: Some(TypeExpr::named("() -> Unit")),
                inline_constraint: false,
            }],
            return_type: Some(TypeExpr::named("Unit")),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body: Expr::Block {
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
            doc: None,
            position: Some(pos),
        });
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

    pub(super) fn lower_static_cell_assign(
        &mut self,
        target: &DartExpr,
        op: Option<&str>,
        value: &DartExpr,
        postfix: bool,
        pos: Position,
    ) -> Option<Expr> {
        let DartExpr::Field {
            target: owner,
            field,
        } = target
        else {
            return None;
        };
        let DartExpr::Ident(class) = owner.as_ref() else {
            return None;
        };
        if !self.is_mutable_static(class, field) {
            return None;
        }
        let getter = static_cell_get(class, field);
        let setter = static_cell_set(class, field);
        self.record_mutable_import(class, &getter);
        self.record_mutable_import(class, &setter);
        let rhs = self.lower_expr(value);
        let old = "__dart#static_old";
        let next = "__dart#static_next";
        let mut stmts = Vec::new();
        let next_expr = if let Some(bin_op) = op {
            stmts.push(let_imm(
                old,
                Expr::Call {
                    function: Box::new(Expr::Identifier(getter)),
                    arguments: Vec::new(),
                    named_arguments: Vec::new(),
                },
                pos,
            ));
            super::lower_forms::apply_compound_op(
                bin_op,
                Expr::Identifier(old.to_owned()),
                rhs,
                pos,
            )
        } else {
            rhs
        };
        stmts.push(let_imm(next, next_expr, pos));
        stmts.push(Stmt::Expr {
            value: Expr::Call {
                function: Box::new(Expr::Identifier(setter)),
                arguments: vec![Expr::Identifier(next.to_owned())],
                named_arguments: Vec::new(),
            },
            doc: None,
            position: Some(pos),
        });
        let result = if postfix && op.is_some() {
            Expr::Identifier(old.to_owned())
        } else {
            Expr::Identifier(next.to_owned())
        };
        Some(Expr::Block {
            statements: stmts,
            value: Some(Box::new(result)),
            position: Some(pos),
        })
    }
}

fn let_imm(name: &str, value: Expr, pos: Position) -> Stmt {
    Stmt::Let {
        name: name.to_owned(),
        mutable: false,
        ty: None,
        value,
        doc: None,
        position: Some(pos),
    }
}
