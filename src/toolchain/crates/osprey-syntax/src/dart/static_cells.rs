//! [FLAVOR-DART-STATIC-CELLS] Mutable static class fields and top-level
//! variables (`class == ""`) backed by single-slot Osprey algebraic effects.
use super::ast::{
    DartClass, DartDecl, DartExpr, DartField, DartFile, DartFnBody, DartParam, DartStmt, DartType,
    DartVar,
};
use super::lower::Lowerer;
use super::lower_forms::{plain_fn, positional_call};
use super::mutable_store::op_decl;
use super::token::Comment;
use osprey_ast::{Expr, HandlerArm, Position, Stage, Stmt, TypeExpr};
use std::collections::{BTreeMap, BTreeSet};

fn cell_name(class: &str, field: &str, suffix: &str) -> String {
    if class.is_empty() {
        format!("{field}{suffix}")
    } else {
        format!("{class}_{field}{suffix}")
    }
}

pub(super) fn static_cell_effect(class: &str, field: &str) -> String {
    cell_name(class, field, "_Cell")
}

pub(super) fn static_cell_get(class: &str, field: &str) -> String {
    if class.is_empty() {
        field.to_owned()
    } else {
        format!("{class}_{field}_get")
    }
}

pub(super) fn static_cell_set(class: &str, field: &str) -> String {
    cell_name(class, field, "_set")
}

pub(super) fn static_cell_runner(class: &str, field: &str) -> String {
    cell_name(class, field, "_Cell_run")
}

struct ScanCtx<'a> {
    classes: &'a BTreeMap<String, (usize, DartClass)>,
    top_vars: BTreeSet<&'a str>,
    found: BTreeSet<(String, String)>,
}

/// Discover mutated `(class, field)` static fields and `("", name)` top-level
/// variables. A top-level variable holding a mutable-store object is a cell
/// too, so its initializer runs once and every use sees that one object (#767).
pub(super) fn collect_mutable_statics(
    files: &[(&DartFile, &[Comment])],
    classes: &BTreeMap<String, (usize, DartClass)>,
    mutable_classes: &BTreeSet<String>,
) -> BTreeSet<(String, String)> {
    let top_vars = files
        .iter()
        .flat_map(|(f, _)| &f.decls)
        .filter_map(|d| match d {
            DartDecl::Var(v) => Some(v.name.as_str()),
            _ => None,
        })
        .collect();
    let mut ctx = ScanCtx {
        classes,
        top_vars,
        found: BTreeSet::new(),
    };
    let empty = BTreeSet::new();
    for (file, _) in files {
        for decl in &file.decls {
            scan_decl(decl, &empty, &mut ctx);
            if let DartDecl::Var(var) = decl
                && holds_store_object(var, mutable_classes)
            {
                let _ = ctx.found.insert((String::new(), var.name.clone()));
            }
        }
    }
    ctx.found
}

fn holds_store_object(var: &DartVar, mutable_classes: &BTreeSet<String>) -> bool {
    let mut ty = super::hierarchy::top_var_inferred_type(var);
    while let Some(DartType::Nullable(inner)) = ty {
        ty = Some(*inner);
    }
    matches!(ty, Some(DartType::Named { name, .. }) if mutable_classes.contains(&name))
}

fn scan_decl(decl: &DartDecl, empty: &BTreeSet<String>, ctx: &mut ScanCtx<'_>) {
    match decl {
        DartDecl::Class(class) => {
            let owner = Some(class.name.as_str());
            for ctor in &class.constructors {
                let shadowed = with_params(empty, &ctor.params);
                for init in &ctor.initializers {
                    scan_expr(owner, init, &shadowed, ctx);
                }
                if let Some(body) = &ctor.body {
                    scan_body(owner, body, &shadowed, ctx);
                }
            }
            for method in &class.methods {
                if let Some(body) = &method.body {
                    scan_body(owner, body, &with_params(empty, &method.params), ctx);
                }
            }
        }
        DartDecl::Function(func) => {
            if let Some(body) = &func.body {
                scan_body(None, body, &with_params(empty, &func.params), ctx);
            }
        }
        DartDecl::Var(var) => {
            if let Some(init) = &var.init {
                scan_expr(None, init, empty, ctx);
            }
        }
        _ => {}
    }
}

fn with_params(base: &BTreeSet<String>, params: &[DartParam]) -> BTreeSet<String> {
    let mut out = base.clone();
    out.extend(params.iter().map(|p| p.name.clone()));
    out
}

fn record_static_field(cls: &str, field: &str, ctx: &mut ScanCtx<'_>) -> bool {
    let matched = ctx.classes.get(cls).is_some_and(|(_, c)| {
        c.fields
            .iter()
            .any(|f| f.is_static && !f.is_final && f.name == field)
    });
    if matched {
        let _ = ctx.found.insert((cls.to_owned(), field.to_owned()));
    }
    matched
}

fn record_unqualified(
    owner: Option<&str>,
    name: &str,
    shadowed: &BTreeSet<String>,
    ctx: &mut ScanCtx<'_>,
) {
    if shadowed.contains(name) {
        return;
    }
    if let Some(cls) = owner
        && (ctx
            .classes
            .get(cls)
            .is_some_and(|(_, c)| c.fields.iter().any(|f| !f.is_static && f.name == name))
            || record_static_field(cls, name, ctx))
    {
        return;
    }
    if ctx.top_vars.contains(name) {
        let _ = ctx.found.insert((String::new(), name.to_owned()));
    }
}

fn record_target(
    owner: Option<&str>,
    target: &DartExpr,
    shadowed: &BTreeSet<String>,
    ctx: &mut ScanCtx<'_>,
) {
    match target {
        DartExpr::Field {
            target: recv,
            field,
        } => {
            if let DartExpr::Ident(cls) = recv.as_ref() {
                let _ = record_static_field(cls, field, ctx);
            }
        }
        DartExpr::Ident(name) => record_unqualified(owner, name, shadowed, ctx),
        _ => {}
    }
}

fn scan_body(
    owner: Option<&str>,
    body: &DartFnBody,
    shadowed: &BTreeSet<String>,
    ctx: &mut ScanCtx<'_>,
) {
    match body {
        DartFnBody::Expr(expr) => scan_expr(owner, expr, shadowed, ctx),
        DartFnBody::Block(stmts, _) => scan_block(owner, stmts, shadowed, ctx),
    }
}

fn scan_block(
    owner: Option<&str>,
    stmts: &[DartStmt],
    shadowed: &BTreeSet<String>,
    ctx: &mut ScanCtx<'_>,
) {
    let mut local = shadowed.clone();
    for stmt in stmts {
        scan_stmt(owner, stmt, &mut local, ctx);
    }
}

fn scan_stmt(
    owner: Option<&str>,
    stmt: &DartStmt,
    shadowed: &mut BTreeSet<String>,
    ctx: &mut ScanCtx<'_>,
) {
    if let Some(name) = super::collection_writes::mutated_in_place(stmt) {
        record_unqualified(owner, name, shadowed, ctx);
    }
    match stmt {
        DartStmt::MemberAssign { target, value, .. } => {
            record_target(owner, target, shadowed, ctx);
            scan_expr(owner, target, shadowed, ctx);
            scan_expr(owner, value, shadowed, ctx);
        }
        DartStmt::Assign { name, value, .. } => {
            record_unqualified(owner, name, shadowed, ctx);
            scan_expr(owner, value, shadowed, ctx);
        }
        DartStmt::Vars(vars) => {
            for var in vars {
                if let Some(init) = &var.init {
                    scan_expr(owner, init, shadowed, ctx);
                }
                let _ = shadowed.insert(var.name.clone());
            }
        }
        DartStmt::Expr(v, _)
        | DartStmt::Return(Some(v), _)
        | DartStmt::Assert { condition: v, .. } => {
            scan_expr(owner, v, shadowed, ctx);
        }
        DartStmt::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            scan_expr(owner, cond, shadowed, ctx);
            scan_block(owner, then_branch, shadowed, ctx);
            if let Some(else_stmts) = else_branch {
                scan_block(owner, else_stmts, shadowed, ctx);
            }
        }
        DartStmt::Block(stmts, _) => scan_block(owner, stmts, shadowed, ctx),
        DartStmt::Switch {
            scrutinee, cases, ..
        } => {
            scan_expr(owner, scrutinee, shadowed, ctx);
            for case in cases {
                scan_block(owner, &case.body, shadowed, ctx);
            }
        }
        DartStmt::ForIn(each) => {
            scan_expr(owner, &each.iterable, shadowed, ctx);
            let mut inner = shadowed.clone();
            let _ = inner.insert(each.variable.name.clone());
            scan_block(owner, &each.body, &inner, ctx);
        }
        DartStmt::Loop(lp) => {
            let mut inner = shadowed.clone();
            for s in &lp.init {
                scan_stmt(owner, s, &mut inner, ctx);
            }
            for expr in lp.condition.iter().chain(&lp.updates) {
                scan_expr(owner, expr, &inner, ctx);
            }
            scan_block(owner, &lp.body, &inner, ctx);
        }
        DartStmt::Try(t) => {
            scan_block(owner, &t.body, shadowed, ctx);
            for c in &t.catches {
                let mut inner = shadowed.clone();
                inner.extend(c.exception.iter().chain(&c.stack).cloned());
                scan_block(owner, &c.body, &inner, ctx);
            }
            if let Some(fin) = &t.finally {
                scan_block(owner, fin, shadowed, ctx);
            }
        }
        _ => {}
    }
}

fn scan_expr(
    owner: Option<&str>,
    expr: &DartExpr,
    shadowed: &BTreeSet<String>,
    ctx: &mut ScanCtx<'_>,
) {
    match expr {
        DartExpr::Assign { target, value, .. } => {
            record_target(owner, target, shadowed, ctx);
            scan_expr(owner, target, shadowed, ctx);
            scan_expr(owner, value, shadowed, ctx);
        }
        DartExpr::Call { callee, args, .. } => {
            scan_expr(owner, callee, shadowed, ctx);
            for arg in args {
                scan_expr(owner, &arg.value, shadowed, ctx);
            }
        }
        DartExpr::Lambda { params, body, .. } => {
            scan_body(owner, body, &with_params(shadowed, params), ctx);
        }
        DartExpr::Binary { left, right, .. }
        | DartExpr::Index {
            target: left,
            index: right,
            ..
        } => {
            scan_expr(owner, left, shadowed, ctx);
            scan_expr(owner, right, shadowed, ctx);
        }
        DartExpr::Ternary {
            cond,
            then_expr,
            else_expr,
        } => {
            for e in [cond.as_ref(), then_expr.as_ref(), else_expr.as_ref()] {
                scan_expr(owner, e, shadowed, ctx);
            }
        }
        DartExpr::Field { target, .. }
        | DartExpr::Unary {
            operand: target, ..
        }
        | DartExpr::NullCheck(target, _)
        | DartExpr::Throw(target)
        | DartExpr::Cast { expr: target, .. }
        | DartExpr::Is { expr: target, .. } => scan_expr(owner, target, shadowed, ctx),
        DartExpr::List(items, _, _) | DartExpr::Record(items) => {
            for item in items {
                scan_expr(owner, item, shadowed, ctx);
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
        // A static with no initializer starts as `null`, as in Dart (#737).
        self.lower_mutable_cell(
            class,
            &field.name,
            field.ty.as_ref(),
            field.init.as_ref(),
            field.pos,
            out,
        );
    }

    pub(super) fn lower_mutable_top_var(&mut self, var: &DartVar, out: &mut Vec<Stmt>) {
        let ty = var
            .ty
            .clone()
            .or_else(|| super::hierarchy::top_var_inferred_type(var));
        self.lower_mutable_cell("", &var.name, ty.as_ref(), var.init.as_ref(), var.pos, out);
    }

    fn lower_mutable_cell(
        &mut self,
        class: &str,
        name: &str,
        field_ty: Option<&DartType>,
        init_expr: Option<&DartExpr>,
        pos: Position,
        out: &mut Vec<Stmt>,
    ) {
        let ty_str = field_ty.map_or_else(|| "any".to_owned(), |t| self.type_string(t));
        let ty = field_ty.map_or_else(|| TypeExpr::named("any"), |t| self.lower_type(t));
        let eff = static_cell_effect(class, name);
        let init = init_expr.map_or_else(super::nullable::null_expr, |e| {
            self.lower_typed_value(e, field_ty)
        });
        let (get_pos, set_pos, handler_pos) = (
            self.next_synth_pos(pos),
            self.next_synth_pos(pos),
            self.next_synth_pos(pos),
        );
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
        out.push(plain_fn(
            static_cell_get(class, name),
            Vec::new(),
            Vec::new(),
            Some(super::synthetic_type(ty.clone())),
            super::state::perform_op(&eff, "get", Vec::new(), get_pos),
            Some(pos),
        ));
        out.push(plain_fn(
            static_cell_set(class, name),
            Vec::new(),
            vec![super::lower_forms::param("value", Some(ty.clone()))],
            Some(TypeExpr::named("Unit")),
            super::state::perform_op(
                &eff,
                "set",
                vec![Expr::Identifier("value".to_owned())],
                set_pos,
            ),
            Some(pos),
        ));
        let cell_ty = field_ty.map(|_| super::synthetic_type(ty));
        out.push(static_cell_runner_fn(
            class,
            name,
            eff,
            cell_ty,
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
        Some(positional_call(&getter, Vec::new()))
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

    fn static_member_type(&self, class: &str, field: &str, setter: bool) -> Option<DartType> {
        let (_, cls) = self.project?.classes.get(class)?;
        if setter {
            let name = format!("set_{field}");
            cls.methods
                .iter()
                .find(|m| m.is_static && m.is_setter && m.name == name)
                .and_then(|m| m.params.first()?.ty.clone())
        } else {
            cls.fields
                .iter()
                .find(|f| f.is_static && f.name == field)?
                .ty
                .clone()
        }
    }

    fn emit_setter_assign(
        &mut self,
        read: Option<Expr>,
        setter: &str,
        value: &DartExpr,
        expected: Option<&DartType>,
        mode: AssignMode<'_>,
        pos: Position,
    ) -> Expr {
        let rhs = if mode.op.is_none() {
            self.lower_typed_value(value, expected)
        } else {
            self.lower_expr(value)
        };
        if mode.op.is_none() && !mode.as_expr {
            return positional_call(setter, vec![rhs]);
        }
        let (old, next) = ("__dart#static_old", "__dart#static_next");
        let mut stmts = Vec::new();
        let next_expr = if let (Some(bin_op), Some(read_expr)) = (mode.op, read) {
            stmts.push(let_imm(old, read_expr, pos));
            let value_hint = self.expression_type_hint(value);
            super::lower_forms::apply_compound_op(
                bin_op,
                expected,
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
            value: positional_call(setter, vec![Expr::Identifier(next.to_owned())]),
            doc: None,
            position: Some(pos),
        });
        let result = Expr::Identifier(
            if mode.postfix && mode.op.is_some() {
                old
            } else {
                next
            }
            .to_owned(),
        );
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
            let (getter, setter) = (
                static_cell_get(&class, &field),
                static_cell_set(&class, &field),
            );
            self.record_mutable_import(&class, &getter);
            self.record_mutable_import(&class, &setter);
            let read = op.map(|_| positional_call(&getter, Vec::new()));
            let expected = self.static_member_type(&class, &field, false);
            return Some(self.emit_setter_assign(
                read,
                &setter,
                value,
                expected.as_ref(),
                mode,
                pos,
            ));
        }
        if self.has_static_setter(&class, &field) {
            let read = op.map(|_| self.lower_static_member_reference(&class, &field));
            let expected = self.static_member_type(&class, &field, true);
            return Some(self.emit_setter_assign(
                read,
                &format!("{class}_set_{field}"),
                value,
                expected.as_ref(),
                mode,
                pos,
            ));
        }
        None
    }

    /// The setter of the top-level cell `name`, imported when another
    /// library declares it.
    pub(super) fn top_cell_setter(&mut self, name: &str) -> String {
        let setter = static_cell_set("", name);
        if let Some(ns) = self
            .project
            .and_then(|p| p.top_var_namespaces.get(name))
            .cloned()
            && self.library.is_none_or(|l| l.namespace() != ns)
        {
            let _ = self.mutable_imports.insert((ns, setter.clone()));
        }
        setter
    }

    /// The declared or inferred type of the top-level variable `name`.
    pub(super) fn top_var_type(&self, name: &str) -> Option<DartType> {
        self.project
            .and_then(|p| p.top_var_types.get(name))
            .cloned()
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
        if self.bindings.contains_key(name) {
            return None;
        }
        let mode = AssignMode {
            op,
            postfix,
            as_expr,
        };
        if self.is_mutable_static("", name) {
            let setter = self.top_cell_setter(name);
            let read = op.map(|_| self.lower_ident(name));
            let expected = self.top_var_type(name);
            return Some(self.emit_setter_assign(
                read,
                &setter,
                value,
                expected.as_ref(),
                mode,
                pos,
            ));
        }
        if !self.project.is_some_and(|p| p.top_setters.contains(name)) {
            return None;
        }
        let read = op.map(|_| self.lower_ident(name));
        let setter = format!("set_{name}");
        let expected = self
            .project
            .and_then(|p| p.top_fn_params.get(&setter)?.first()?.clone());
        Some(self.emit_setter_assign(read, &setter, value, expected.as_ref(), mode, pos))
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
    cell_ty: Option<TypeExpr>,
    init: Expr,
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
    let handler = Expr::Handler {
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
                body: set_body,
                position: Some(pos),
            },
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
                ty: cell_ty,
                value: init,
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(handler)),
            position: Some(pos),
        },
        pos,
    )
}
