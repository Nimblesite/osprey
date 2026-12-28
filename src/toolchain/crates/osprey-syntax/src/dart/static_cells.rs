//! [FLAVOR-DART-STATIC-CELLS] Mutable static class fields and top-level
//! variables (`class == ""`) backed by single-slot Osprey algebraic effects.
use super::alias_caches::Cache;
use super::ast::{
    DartClass, DartDecl, DartExpr, DartField, DartFile, DartFnBody, DartParam, DartStmt, DartTry,
    DartType, DartVar,
};
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use super::token::Comment;
use osprey_ast::{Expr, Position, Stmt};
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
    /// How many closures the scan is inside.
    closures: usize,
    counted: Counted,
    /// A function whose map does not count.
    cache: Option<Cache<'a>>,
}

/// Which uses of a name a scan finds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Counted {
    /// Every write.
    Writes,
    /// Every read and write.
    Everywhere,
    /// Every write made inside a closure.
    ClosureWrites,
    /// Every read and write made inside a closure.
    InClosures,
    /// A write made inside a closure, or after one that reads the name.
    Shared {
        /// Whether a closure has read the name by now.
        captured: bool,
    },
}

impl<'a> ScanCtx<'a> {
    fn new(classes: &'a BTreeMap<String, (usize, DartClass)>, top_vars: BTreeSet<&'a str>) -> Self {
        Self {
            classes,
            top_vars,
            found: BTreeSet::new(),
            closures: 0,
            counted: Counted::Writes,
            cache: None,
        }
    }

    /// Scan code that runs again, where what it did last time counts.
    fn repeated(&mut self, scan: impl Fn(&mut Self)) {
        scan(self);
        if matches!(self.counted, Counted::Shared { .. }) {
            scan(self);
        }
    }

    /// Scan code that writes the locals around it as a closure does.
    fn captured(&mut self, scan: impl FnOnce(&mut Self)) {
        self.closures = self.closures.saturating_add(1);
        scan(self);
        self.closures = self.closures.saturating_sub(1);
    }
}

/// Whether a closure or local function in `stmts` writes the local `name`
/// ([FLAVOR-DART-LOCAL-CELLS]).
pub(super) fn closure_writes(stmts: &[DartStmt], name: &str) -> bool {
    finds(stmts, name, Counted::ClosureWrites)
}

/// Whether one writes it, or reads it and may run after a later write
/// ([FLAVOR-DART-MIRRORED-LOCALS]).
pub(super) fn closure_shares(stmts: &[DartStmt], name: &str) -> bool {
    finds(stmts, name, Counted::Shared { captured: false })
}

/// Whether `stmts` write the local `name` anywhere.
pub(super) fn writes(stmts: &[DartStmt], name: &str) -> bool {
    finds(stmts, name, Counted::Writes)
}

/// Whether `stmts` read or write `name`.
pub(super) fn mentions(stmts: &[DartStmt], name: &str) -> bool {
    mentions_but(stmts, name, None)
}

/// The same, but for where `name` is the map of `cache`.
pub(super) fn mentions_but(stmts: &[DartStmt], name: &str, cache: Option<Cache<'_>>) -> bool {
    finds_but(stmts, name, Counted::Everywhere, cache)
}

/// Whether `body` reads or writes `name`.
pub(super) fn mentions_in(body: &DartFnBody, name: &str) -> bool {
    match body {
        DartFnBody::Block(stmts, _) => mentions(stmts, name),
        DartFnBody::Expr(value) => {
            mentions(&[DartStmt::Expr(value.clone(), Position::default())], name)
        }
    }
}

/// Whether a closure or local function in `stmts` reads or writes `name`.
pub(super) fn closure_uses(stmts: &[DartStmt], name: &str) -> bool {
    finds(stmts, name, Counted::InClosures)
}

fn finds(stmts: &[DartStmt], name: &str, counted: Counted) -> bool {
    finds_but(stmts, name, counted, None)
}

fn finds_but(stmts: &[DartStmt], name: &str, counted: Counted, cache: Option<Cache<'_>>) -> bool {
    let classes = BTreeMap::new();
    let mut ctx = ScanCtx {
        counted,
        cache,
        ..ScanCtx::new(&classes, BTreeSet::from([name]))
    };
    scan_block(None, stmts, &BTreeSet::new(), &mut ctx);
    !ctx.found.is_empty()
}

/// Discover mutated `(class, field)` static fields and `("", name)` top-level
/// variables. A top-level variable holding a mutable-store object is a cell
/// too, so its initializer runs once and every use sees that one object (#767),
/// as is one whose initializer is more than plain data ([FLAVOR-DART-LAZY-CELLS]).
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
    let mut ctx = ScanCtx::new(classes, top_vars);
    let empty = BTreeSet::new();
    let typed = super::lazy_cells::KnownTypes::of(files);
    for (file, _) in files {
        for decl in &file.decls {
            scan_decl(decl, &empty, &mut ctx);
            ctx.found.extend(once_cells(decl, mutable_classes, &typed));
        }
    }
    ctx.found
}

/// The cells `decl` needs so an initializer runs once: a top-level variable
/// holding a store object, and a top-level variable or static field computed
/// by more than plain data whose type is known, since its slot is typed.
fn once_cells(
    decl: &DartDecl,
    mutable_classes: &BTreeSet<String>,
    typed: &super::lazy_cells::KnownTypes<'_>,
) -> Vec<(String, String)> {
    match decl {
        DartDecl::Var(var)
            if holds_store_object(var, mutable_classes)
                || typed.once(var.ty.as_ref(), var.init.as_ref()) =>
        {
            vec![(String::new(), var.name.clone())]
        }
        DartDecl::Class(class) => class
            .fields
            .iter()
            .filter(|f| f.is_static && typed.once(f.ty.as_ref(), f.init.as_ref()))
            .map(|f| (class.name.clone(), f.name.clone()))
            .collect(),
        _ => Vec::new(),
    }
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

/// The read of `name`, which only some scans count.
fn record_read(
    owner: Option<&str>,
    name: &str,
    shadowed: &BTreeSet<String>,
    ctx: &mut ScanCtx<'_>,
) {
    match &mut ctx.counted {
        Counted::Writes | Counted::ClosureWrites => {}
        Counted::Everywhere | Counted::InClosures => record_unqualified(owner, name, shadowed, ctx),
        Counted::Shared { captured } => {
            let here = ctx.top_vars.contains(name) && !shadowed.contains(name);
            *captured |= ctx.closures > 0 && here;
        }
    }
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
    let counted = match ctx.counted {
        Counted::Writes | Counted::Everywhere => true,
        Counted::ClosureWrites | Counted::InClosures => ctx.closures > 0,
        Counted::Shared { captured } => captured || ctx.closures > 0,
    };
    if ctx.top_vars.contains(name) && counted {
        let _ = ctx.found.insert((String::new(), name.to_owned()));
    }
}

/// `target = value`, which writes the collection `target` is inside of too.
fn record_target(
    owner: Option<&str>,
    target: &DartExpr,
    shadowed: &BTreeSet<String>,
    ctx: &mut ScanCtx<'_>,
) {
    if let Some(collection) = super::collection_writes::written_inside(target) {
        record_target(owner, collection, shadowed, ctx);
    }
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
    match stmt {
        DartStmt::MemberAssign { target, value, .. } => {
            scan_expr(owner, target, shadowed, ctx);
            scan_expr(owner, value, shadowed, ctx);
            record_target(owner, target, shadowed, ctx);
        }
        DartStmt::Assign { name, value, .. } => {
            scan_expr(owner, value, shadowed, ctx);
            record_unqualified(owner, name, shadowed, ctx);
        }
        DartStmt::Vars(vars) => {
            for var in vars {
                match &var.init {
                    // [FLAVOR-DART-LATE-LOCALS] It runs at the first read.
                    Some(init) if super::late_locals::waits(var) => {
                        ctx.captured(|ctx| scan_expr(owner, init, shadowed, ctx));
                    }
                    Some(init) => scan_expr(owner, init, shadowed, ctx),
                    None => {}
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
            if let Some(index) = &each.index {
                let _ = inner.insert(index.name.clone());
            }
            ctx.repeated(|ctx| scan_block(owner, &each.body, &inner, ctx));
        }
        DartStmt::Loop(lp) => {
            let mut inner = shadowed.clone();
            for s in &lp.init {
                scan_stmt(owner, s, &mut inner, ctx);
            }
            ctx.repeated(|ctx| {
                if let Some(condition) = &lp.condition {
                    scan_expr(owner, condition, &inner, ctx);
                }
                scan_block(owner, &lp.body, &inner, ctx);
                for expr in &lp.updates {
                    scan_expr(owner, expr, &inner, ctx);
                }
            });
        }
        DartStmt::Try(t) => scan_try(owner, t, shadowed, ctx),
        DartStmt::Return(None, _)
        | DartStmt::Break(_)
        | DartStmt::Continue(_)
        | DartStmt::Rethrow(_)
        | DartStmt::Unlowered { .. } => {}
    }
}

/// A `throw` leaves the code of a `try` for a clause or the `finally`, which
/// see every write made before it. So that code writes a local as a closure
/// does, through a cell, and never by rebinding it ([FLAVOR-DART-THROW]).
fn scan_try(owner: Option<&str>, t: &DartTry, shadowed: &BTreeSet<String>, ctx: &mut ScanCtx<'_>) {
    scan_block(owner, &t.body, shadowed, ctx);
    for clause in &t.catches {
        let mut inner = shadowed.clone();
        inner.extend(clause.exception.iter().chain(&clause.stack).cloned());
        scan_block(owner, &clause.body, &inner, ctx);
    }
    scan_block(owner, t.finally.as_deref().unwrap_or(&[]), shadowed, ctx);
}

fn scan_expr(
    owner: Option<&str>,
    expr: &DartExpr,
    shadowed: &BTreeSet<String>,
    ctx: &mut ScanCtx<'_>,
) {
    scan_operands(owner, expr, shadowed, ctx);
    if let Some(collection) = super::collection_writes::written_by(expr) {
        record_target(owner, collection, shadowed, ctx);
    }
}

fn scan_operands(
    owner: Option<&str>,
    expr: &DartExpr,
    shadowed: &BTreeSet<String>,
    ctx: &mut ScanCtx<'_>,
) {
    match expr {
        DartExpr::Ident(name) => record_read(owner, name, shadowed, ctx),
        DartExpr::Assign { target, value, .. } => {
            scan_expr(owner, target, shadowed, ctx);
            scan_expr(owner, value, shadowed, ctx);
            record_target(owner, target, shadowed, ctx);
        }
        DartExpr::Call { callee, args, .. } => {
            let map = ctx.cache.and_then(|cache| cache.map_of(callee, args));
            scan_expr(owner, callee, shadowed, ctx);
            for (place, arg) in args.iter().enumerate() {
                if map != Some(place) || !matches!(arg.value, DartExpr::Ident(_)) {
                    scan_expr(owner, &arg.value, shadowed, ctx);
                }
            }
        }
        DartExpr::Lambda { params, body, .. } => {
            ctx.captured(|ctx| scan_body(owner, body, &with_params(shadowed, params), ctx));
        }
        DartExpr::NullAware {
            target,
            binder,
            rest,
        } => {
            scan_expr(owner, target, shadowed, ctx);
            let mut inner = shadowed.clone();
            let _ = inner.insert(binder.clone());
            scan_expr(owner, rest, &inner, ctx);
        }
        DartExpr::SwitchExpr {
            scrutinee, arms, ..
        } => scan_switch_expr(owner, scrutinee, arms, shadowed, ctx),
        DartExpr::CollectionFor {
            variable,
            iterable,
            item,
            ..
        } => {
            scan_expr(owner, iterable, shadowed, ctx);
            let mut inner = shadowed.clone();
            let _ = inner.insert(variable.name.clone());
            scan_expr(owner, item, &inner, ctx);
        }
        DartExpr::CollectionForLoop { parts, item, .. } => {
            let mut inner = shadowed.clone();
            if let Some(init) = &parts.init {
                scan_stmt(owner, init, &mut inner, ctx);
            }
            for expr in parts.condition.as_deref().into_iter().chain(&parts.updates) {
                scan_expr(owner, expr, &inner, ctx);
            }
            scan_expr(owner, item, &inner, ctx);
        }
        other => {
            for child in super::local_slots::direct_children(other) {
                scan_expr(owner, child, shadowed, ctx);
            }
        }
    }
}

fn scan_switch_expr(
    owner: Option<&str>,
    scrutinee: &DartExpr,
    arms: &[super::ast::DartSwitchArm],
    shadowed: &BTreeSet<String>,
    ctx: &mut ScanCtx<'_>,
) {
    scan_expr(owner, scrutinee, shadowed, ctx);
    for arm in arms {
        let mut inner = shadowed.clone();
        collect_pattern_names(&arm.pattern, &mut inner);
        if let Some(guard) = &arm.guard {
            scan_expr(owner, guard, &inner, ctx);
        }
        scan_expr(owner, &arm.body, &inner, ctx);
    }
}

pub(super) fn collect_pattern_names(pattern: &super::ast::DartPattern, out: &mut BTreeSet<String>) {
    match pattern {
        super::ast::DartPattern::Binding(name)
        | super::ast::DartPattern::TypedBinding { name, .. } => {
            let _ = out.insert(name.clone());
        }
        super::ast::DartPattern::Record(items) | super::ast::DartPattern::Or(items) => {
            for item in items {
                collect_pattern_names(item, out);
            }
        }
        super::ast::DartPattern::Variant { fields, .. } => {
            for (_, binder) in fields {
                let _ = out.insert(binder.clone());
            }
        }
        super::ast::DartPattern::Wildcard
        | super::ast::DartPattern::Literal(_)
        | super::ast::DartPattern::Qualified(..)
        | super::ast::DartPattern::Unlowered { .. } => {}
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
        let getter = out.len();
        self.lower_mutable_cell("", &var.name, ty.as_ref(), var.init.as_ref(), var.pos, out);
        if let Some(Stmt::Function { doc, .. }) = out.get_mut(getter) {
            *doc = self.doc_before(var.start);
        }
    }

    pub(super) fn lower_static_cell_read(&mut self, class: &str, field: &str) -> Option<Expr> {
        if !self.is_mutable_static(class, field) {
            return None;
        }
        let getter = static_cell_get(class, field);
        self.record_member_import(class, &getter);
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
                (!self.is_local(cls) && self.project.is_some_and(|p| p.classes.contains_key(cls)))
                    .then(|| (cls.clone(), field.clone()))
            }
            DartExpr::Ident(field) => {
                if self.is_local(field) || self.current_fields.contains(field) {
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

    /// `value` (combined with `read` by a compound `mode`) written through
    /// `setter`, which builds the write from the new value.
    pub(super) fn emit_setter_assign(
        &mut self,
        read: Option<Expr>,
        setter: &dyn Fn(Expr) -> Expr,
        value: &DartExpr,
        expected: Option<&DartType>,
        mode: AssignMode<'_>,
        pos: Position,
    ) -> Expr {
        if mode.op.is_none() && !mode.as_expr {
            return setter(self.lower_typed_value(value, expected));
        }
        // `x = 7` answers the `int`, whatever `x` can hold.
        let filled = expected.filter(|_| mode.op.is_none() && !self.may_be_null(value));
        let filled = filled.filter(|ty| matches!(ty, DartType::Nullable(_)));
        let rhs = match filled {
            Some(ty) => self.lower_typed_value(value, Some(ty.non_nullable())),
            None if mode.op.is_none() => self.lower_typed_value(value, expected),
            None => self.lower_expr(value),
        };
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
        let stored = Expr::Identifier(next.to_owned());
        let stored = match filled {
            Some(_) => super::nullable::some_expr(stored),
            None => stored,
        };
        stmts.push(Stmt::Expr {
            value: setter(stored),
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
            self.record_member_import(&class, &getter);
            self.record_member_import(&class, &setter);
            let read = op.map(|_| positional_call(&getter, Vec::new()));
            let expected = self.static_member_type(&class, &field, false);
            return Some(self.emit_setter_assign(
                read,
                &|v| positional_call(&setter, vec![v]),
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
                &|v| positional_call(&format!("{class}_set_{field}"), vec![v]),
                value,
                expected.as_ref(),
                mode,
                pos,
            ));
        }
        None
    }

    /// Whether `value` is known to be `null` at times.
    pub(super) fn may_be_null(&self, value: &DartExpr) -> bool {
        matches!(value, DartExpr::Null)
            || matches!(
                self.expression_type_hint(value),
                Some(DartType::Nullable(_))
            )
    }

    /// Whether `value` is of a type of Dart's own that takes no `null`, so that
    /// `value ?? other` is `value` and never runs `other`.
    pub(super) fn is_never_null(&self, value: &DartExpr) -> bool {
        matches!(
            self.expression_type_hint(value),
            Some(DartType::Named { name, .. })
                if matches!(name.as_str(), "int" | "double" | "num" | "bool" | "String")
        )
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
            let library = (ns, "Library".to_owned());
            let _ = self.member_imports.insert((library, setter.clone()));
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
                &|v| positional_call(&setter, vec![v]),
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
        Some(self.emit_setter_assign(
            read,
            &|v| positional_call(&setter, vec![v]),
            value,
            expected.as_ref(),
            mode,
            pos,
        ))
    }
}

#[derive(Clone, Copy)]
pub(super) struct AssignMode<'a> {
    pub(super) op: Option<&'a str>,
    pub(super) postfix: bool,
    pub(super) as_expr: bool,
}

fn let_imm(name: &str, value: Expr, pos: Position) -> Stmt {
    super::lower_forms::let_stmt(name, value, Some(pos))
}
