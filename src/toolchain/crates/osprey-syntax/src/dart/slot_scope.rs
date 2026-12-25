//! Scoped type discovery for Dart local slots ([FLAVOR-DART-LOCAL-SLOTS]).
//!
//! Resolves concrete local variable types in lexical scope (top-level
//! declarations, class members, parameters, and earlier locals) while tracking
//! only the enclosing class and method/function type parameters so an unrelated
//! generic type parameter elsewhere in the file cannot hide a concrete class.
use super::ast::{
    DartClass, DartDecl, DartExpr, DartFile, DartFnBody, DartLoop, DartParam, DartStmt, DartTry,
    DartType, DartVar,
};
use super::library_parts::SyntaxFile;
use osprey_ast::Position;
use std::collections::{BTreeMap, BTreeSet};

type Env = BTreeMap<String, DartType>;
type SlotTypes = BTreeMap<String, (DartType, Position)>;

/// Project-wide class names and declared return/field types used to resolve
/// `var` initializers before [`super::hierarchy::ProjectIndex`] is built.
pub(super) struct SlotScope {
    classes: BTreeSet<String>,
    top_types: Env,
    class_members: BTreeMap<String, Env>,
}

impl SlotScope {
    pub(super) fn from_files(files: &[SyntaxFile]) -> Self {
        let mut scope = Self {
            classes: BTreeSet::new(),
            top_types: BTreeMap::new(),
            class_members: BTreeMap::new(),
        };
        for file in files.iter().flatten().map(|(file, _)| file) {
            scope.index_file(file);
        }
        scope
    }

    fn index_file(&mut self, file: &DartFile) {
        for decl in &file.decls {
            match decl {
                DartDecl::Class(class) => self.index_class(class),
                DartDecl::Enum { name, .. } => {
                    let _ = self.classes.insert(name.clone());
                }
                DartDecl::Function(func) => {
                    if let Some(ret) = &func.return_type {
                        drop(self.top_types.insert(func.name.clone(), ret.clone()));
                    }
                }
                DartDecl::Var(var) => {
                    if let Some(ty) = super::hierarchy::top_var_inferred_type(var) {
                        drop(self.top_types.insert(var.name.clone(), ty));
                    }
                }
                _ => {}
            }
        }
    }

    fn index_class(&mut self, class: &DartClass) {
        let _ = self.classes.insert(class.name.clone());
        let mut members = BTreeMap::new();
        for field in &class.fields {
            let ty = field.ty.clone().or_else(|| {
                field
                    .init
                    .as_ref()
                    .and_then(|e| super::hierarchy::written_type(e, field.pos))
            });
            if let Some(ty) = ty {
                drop(members.insert(field.name.clone(), ty));
            }
        }
        for method in &class.methods {
            if let Some(ret) = &method.return_type {
                drop(members.insert(method.name.clone(), ret.clone()));
            }
        }
        drop(self.class_members.insert(class.name.clone(), members));
    }

    fn expr_type(&self, expr: &DartExpr, env: &Env, pos: Position) -> Option<DartType> {
        match expr {
            DartExpr::Ident(name) => env.get(name).or_else(|| self.top_types.get(name)).cloned(),
            DartExpr::NullCheck(inner, _) => self
                .expr_type(inner, env, pos)
                .map(|ty| ty.non_nullable().clone()),
            DartExpr::Cast { ty, .. } => Some(ty.clone()),
            DartExpr::Call {
                callee,
                type_args,
                pos: call_pos,
                ..
            } => self.call_type(callee, type_args, env, *call_pos),
            DartExpr::Field { target, field } => self.field_type(target, field, env, pos),
            DartExpr::Cascade { target, .. } => self.expr_type(target, env, pos),
            other => super::hierarchy::written_type(other, pos),
        }
    }

    fn field_type(
        &self,
        target: &DartExpr,
        field: &str,
        env: &Env,
        pos: Position,
    ) -> Option<DartType> {
        let DartType::Named { name, .. } = self.expr_type(target, env, pos)?.non_nullable().clone()
        else {
            return None;
        };
        self.class_members.get(&name)?.get(field).cloned()
    }

    fn call_type(
        &self,
        callee: &DartExpr,
        type_args: &[DartType],
        env: &Env,
        pos: Position,
    ) -> Option<DartType> {
        match callee {
            DartExpr::Ident(name) if self.classes.contains(name) => Some(DartType::Named {
                name: name.clone(),
                args: type_args.to_vec(),
                pos,
            }),
            DartExpr::Ident(name) => env.get(name).or_else(|| self.top_types.get(name)).cloned(),
            DartExpr::Field { target, field } => {
                self.qualified_call_type(callee, target, field, type_args, env, pos)
            }
            _ => None,
        }
    }

    fn qualified_call_type(
        &self,
        callee: &DartExpr,
        target: &DartExpr,
        field: &str,
        type_args: &[DartType],
        env: &Env,
        pos: Position,
    ) -> Option<DartType> {
        if let DartExpr::Ident(cls) = target
            && self.classes.contains(cls)
        {
            return self
                .class_members
                .get(cls)
                .and_then(|m| m.get(field))
                .cloned()
                .or_else(|| {
                    Some(DartType::Named {
                        name: cls.clone(),
                        args: type_args.to_vec(),
                        pos,
                    })
                });
        }
        self.expr_type(callee, env, pos)
    }
}

/// Collect every concrete slot type needed by closure-written locals in `file`.
pub(super) fn collect_file_slot_types(file: &DartFile, scope: &SlotScope, types: &mut SlotTypes) {
    let empty_env = BTreeMap::new();
    let empty_scope = BTreeSet::new();
    for decl in &file.decls {
        match decl {
            DartDecl::Class(class) => collect_class(class, scope, types),
            DartDecl::Function(func) => {
                if let Some(body) = &func.body {
                    let type_scope = func.type_params.iter().cloned().collect();
                    let env = params_env(BTreeMap::new(), &func.params, None);
                    Collector {
                        scope,
                        type_scope: &type_scope,
                        types,
                    }
                    .body(body, &env);
                }
            }
            DartDecl::Var(var) => {
                if let Some(init) = &var.init {
                    Collector {
                        scope,
                        type_scope: &empty_scope,
                        types,
                    }
                    .expr(init, &empty_env);
                }
            }
            _ => {}
        }
    }
}

fn collect_class(class: &DartClass, scope: &SlotScope, types: &mut SlotTypes) {
    let class_scope: BTreeSet<String> = class.type_params.iter().cloned().collect();
    let base_env = scope
        .class_members
        .get(&class.name)
        .cloned()
        .unwrap_or_default();
    for ctor in &class.constructors {
        let env = params_env(base_env.clone(), &ctor.params, Some(class));
        let mut collector = Collector {
            scope,
            type_scope: &class_scope,
            types,
        };
        for init in &ctor.initializers {
            collector.expr(init, &env);
        }
        if let Some(body) = &ctor.body {
            collector.body(body, &env);
        }
    }
    for method in &class.methods {
        if let Some(body) = &method.body {
            let mut type_scope = class_scope.clone();
            type_scope.extend(method.type_params.iter().cloned());
            let env = params_env(base_env.clone(), &method.params, None);
            Collector {
                scope,
                type_scope: &type_scope,
                types,
            }
            .body(body, &env);
        }
    }
}

fn params_env(mut env: Env, params: &[DartParam], class: Option<&DartClass>) -> Env {
    for param in params {
        let ty = param.ty.clone().or_else(|| {
            class.and_then(|cls| {
                cls.fields
                    .iter()
                    .find(|f| f.name == param.name)
                    .and_then(|f| f.ty.clone())
            })
        });
        if let Some(ty) = ty {
            drop(env.insert(param.name.clone(), ty));
        }
    }
    env
}

struct Collector<'a> {
    scope: &'a SlotScope,
    type_scope: &'a BTreeSet<String>,
    types: &'a mut SlotTypes,
}

impl Collector<'_> {
    fn body(&mut self, body: &DartFnBody, env: &Env) {
        match body {
            DartFnBody::Block(stmts, _) => self.block(stmts, env),
            DartFnBody::Expr(expr) => self.expr(expr, env),
        }
    }

    fn block(&mut self, stmts: &[DartStmt], outer: &Env) {
        let mut env = outer.clone();
        for (index, stmt) in stmts.iter().enumerate() {
            let rest = stmts.get(index + 1..).unwrap_or_default();
            if let DartStmt::Vars(vars) = stmt {
                self.vars(vars, rest, &mut env);
            } else {
                self.stmt(stmt, &env);
            }
        }
    }

    fn vars(&mut self, vars: &[DartVar], rest: &[DartStmt], env: &mut Env) {
        for (idx, var) in vars.iter().enumerate() {
            if let Some(init) = &var.init {
                self.expr(init, env);
            }
            let tail = var_tail(vars.get(idx + 1..).unwrap_or_default(), rest);
            let inferred = var.ty.clone().or_else(|| {
                var.init
                    .as_ref()
                    .and_then(|e| self.scope.expr_type(e, env, var.pos))
            });
            if let Some(ty) = &inferred {
                drop(env.insert(var.name.clone(), ty.clone()));
            }
            if super::static_cells::needs_cell(&tail, &var.name, inferred.as_ref())
                && let Some(raw_ty) = inferred
            {
                self.record_slot_type(var, raw_ty);
            }
        }
    }

    fn record_slot_type(&mut self, var: &DartVar, raw_ty: DartType) {
        let checked = DartVar {
            ty: Some(raw_ty.clone()),
            ..var.clone()
        };
        let ty = super::definite_assignment::starts_null(&checked)
            .and_then(|u| u.ty)
            .unwrap_or(raw_ty);
        if let Some(key) = super::local_slots::slot_key(&ty)
            && !self
                .type_scope
                .iter()
                .any(|name| super::local_slots::names_type(&ty, name))
        {
            drop(self.types.insert(key, (ty, var.pos)));
        }
    }

    fn stmt(&mut self, stmt: &DartStmt, env: &Env) {
        match stmt {
            DartStmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.expr(cond, env);
                self.block(then_branch, env);
                if let Some(otherwise) = else_branch {
                    self.block(otherwise, env);
                }
            }
            DartStmt::Block(inner, _) => self.block(inner, env),
            DartStmt::Switch {
                scrutinee, cases, ..
            } => {
                self.expr(scrutinee, env);
                for case in cases {
                    self.block(&case.body, env);
                }
            }
            DartStmt::ForIn(each) => {
                self.expr(&each.iterable, env);
                let inner = params_env(env.clone(), std::slice::from_ref(&each.variable), None);
                let inner = match &each.index {
                    Some(index) => params_env(inner, std::slice::from_ref(index.as_ref()), None),
                    None => inner,
                };
                self.block(&each.body, &inner);
            }
            DartStmt::Loop(lp) => self.collect_loop(lp, env),
            DartStmt::Try(t) => self.collect_try(t, env),
            DartStmt::Expr(expr, _)
            | DartStmt::Return(Some(expr), _)
            | DartStmt::Assign { value: expr, .. }
            | DartStmt::Assert {
                condition: expr, ..
            } => self.expr(expr, env),
            DartStmt::MemberAssign { target, value, .. } => {
                self.expr(target, env);
                self.expr(value, env);
            }
            DartStmt::Vars(_)
            | DartStmt::Return(None, _)
            | DartStmt::Break(_)
            | DartStmt::Continue(_)
            | DartStmt::Rethrow(_)
            | DartStmt::Unlowered { .. } => {}
        }
    }

    fn collect_loop(&mut self, lp: &DartLoop, env: &Env) {
        let mut inner = env.clone();
        for s in &lp.init {
            if let DartStmt::Vars(vars) = s {
                self.vars(vars, &lp.body, &mut inner);
            } else {
                self.stmt(s, &inner);
            }
        }
        for expr in lp.condition.iter().chain(&lp.updates) {
            self.expr(expr, &inner);
        }
        self.block(&lp.body, &inner);
    }

    fn collect_try(&mut self, t: &DartTry, env: &Env) {
        self.block(&t.body, env);
        for c in &t.catches {
            self.block(&c.body, env);
        }
        if let Some(fin) = &t.finally {
            self.block(fin, env);
        }
    }

    fn expr(&mut self, expr: &DartExpr, env: &Env) {
        match expr {
            DartExpr::Lambda { params, body, .. } => {
                let inner = params_env(env.clone(), params, None);
                self.body(body, &inner);
            }
            DartExpr::SwitchExpr {
                scrutinee, arms, ..
            } => {
                self.expr(scrutinee, env);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.expr(guard, env);
                    }
                    self.expr(&arm.body, env);
                }
            }
            DartExpr::NullAware { target, rest, .. } => {
                self.expr(target, env);
                self.expr(rest, env);
            }
            DartExpr::CollectionFor {
                variable,
                iterable,
                item,
                ..
            } => {
                self.expr(iterable, env);
                let inner = params_env(env.clone(), std::slice::from_ref(variable.as_ref()), None);
                self.expr(item, &inner);
            }
            DartExpr::CollectionForLoop { parts, item, .. } => {
                let mut inner = env.clone();
                if let Some(init) = &parts.init {
                    if let DartStmt::Vars(vars) = init.as_ref() {
                        self.vars(
                            vars,
                            &[DartStmt::Expr((**item).clone(), Position::default())],
                            &mut inner,
                        );
                    } else {
                        self.stmt(init, &inner);
                    }
                }
                for e in parts.condition.as_deref().into_iter().chain(&parts.updates) {
                    self.expr(e, &inner);
                }
                self.expr(item, &inner);
            }
            other => {
                for child in super::local_slots::direct_children(other) {
                    self.expr(child, env);
                }
            }
        }
    }
}

fn var_tail(later: &[DartVar], rest: &[DartStmt]) -> Vec<DartStmt> {
    let mut tail = Vec::with_capacity(rest.len() + 1);
    if !later.is_empty() {
        tail.push(DartStmt::Vars(later.to_vec()));
    }
    tail.extend_from_slice(rest);
    tail
}
