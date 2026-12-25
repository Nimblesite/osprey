//! Algebraic-effect backing store for Dart classes with mutable fields or
//! in-place mutated `List<T>` fields (`.add` / `.clear`) ([FLAVOR-DART-CLASSES]).
//!
//! Each mutable class `C` lowers to a handle record `type C = C { __id: int }`,
//! a fields record `type C_Fields = C_Fields { ... }`, a typed `effect C_Store`,
//! UFCS field getters/setters/list mutators (`__get_f`, `__set_f`, `__add_f`,
//! `__clear_f`), and an entry handler `C_Store_run` installed around `main()`.
use super::ast::{DartArg, DartClass, DartDecl, DartExpr, DartField, DartFile, DartStmt, DartType};
use super::collection_maps::literal_children;
use super::hierarchy::ProjectIndex;
use super::library::DartLibrary;
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use super::nullable;
use crate::Parsed;
use osprey_ast::{
    EffectOperation, Expr, FieldAssignment, HandlerArm, MatchArm, OperationMode, Parameter,
    Pattern, Position, Stage, Stmt, TypeExpr, TypeField, TypeVariant,
};
use std::collections::{BTreeMap, BTreeSet};
mod runner_groups;

const HANDLE_FIELD: &str = "__id";

/// Discover concrete non-generic, non-vtable, non-State classes whose fields
/// are mutated directly or via `List.add` / `List.clear`.
pub(super) fn collect_mutable_classes(
    files: &[(&DartFile, &[super::token::Comment])],
    classes: &BTreeMap<String, (usize, DartClass)>,
    vtable_bases: &BTreeMap<String, super::hierarchy::VtableBase>,
) -> BTreeSet<String> {
    let candidates: BTreeMap<String, &DartClass> = classes
        .iter()
        .filter(|(name, (_, c))| {
            !c.is_abstract
                && !c.is_sealed
                && c.type_params.is_empty()
                && inherits_only_methods(c, classes)
                && !vtable_bases.contains_key(*name)
                && c.fields.iter().any(|f| !f.is_static)
        })
        .map(|(name, (_, c))| (name.clone(), c))
        .collect();
    let mut mutated_list_fields: BTreeSet<String> = BTreeSet::new();
    let mut mutated_assign_fields: BTreeSet<String> = BTreeSet::new();
    let mut mutable_classes: BTreeSet<String> = BTreeSet::new();
    for (file, _) in files {
        for decl in &file.decls {
            match decl {
                DartDecl::Class(class) => {
                    let own_fields: BTreeSet<&str> = class
                        .fields
                        .iter()
                        .filter(|f| !f.is_static)
                        .map(|f| f.name.as_str())
                        .collect();
                    let is_candidate = candidates.contains_key(&class.name);
                    for ctor in &class.constructors {
                        if let Some(body) = &ctor.body {
                            let visible = unshadowed_fields(&own_fields, &ctor.params, body);
                            scan_fn_body(
                                body,
                                is_candidate.then_some((class.name.as_str(), &visible)),
                                &mut mutable_classes,
                                &mut mutated_list_fields,
                                &mut mutated_assign_fields,
                            );
                        }
                    }
                    for method in &class.methods {
                        if method.is_static {
                            continue;
                        }
                        if let Some(body) = &method.body {
                            let visible = unshadowed_fields(&own_fields, &method.params, body);
                            scan_fn_body(
                                body,
                                is_candidate.then_some((class.name.as_str(), &visible)),
                                &mut mutable_classes,
                                &mut mutated_list_fields,
                                &mut mutated_assign_fields,
                            );
                        }
                    }
                }
                DartDecl::Function(func) => {
                    if let Some(body) = &func.body {
                        scan_fn_body(
                            body,
                            None,
                            &mut mutable_classes,
                            &mut mutated_list_fields,
                            &mut mutated_assign_fields,
                        );
                    }
                }
                DartDecl::Var(var) => {
                    if let Some(init) = &var.init {
                        scan_expr(
                            init,
                            None,
                            &mut mutable_classes,
                            &mut mutated_list_fields,
                            &mut mutated_assign_fields,
                        );
                    }
                }
                _ => {}
            }
        }
    }
    for (name, class) in &candidates {
        for field in class.fields.iter().filter(|f| !f.is_static) {
            if is_list_field(field) && mutated_list_fields.contains(&field.name) {
                let _ = mutable_classes.insert(name.clone());
            }
            if !field.is_final
                && mutated_assign_fields.contains(&field.name)
                && !class
                    .methods
                    .iter()
                    .any(|m| m.is_setter && m.name == format!("set_{}", field.name))
            {
                let _ = mutable_classes.insert(name.clone());
            }
        }
    }
    mutable_classes
}

/// A class with no superclass, or one whose superclass's methods were copied
/// into it ([FLAVOR-DART-INHERIT-CONCRETE]): its fields are all its own.
fn inherits_only_methods(
    class: &DartClass,
    classes: &BTreeMap<String, (usize, DartClass)>,
) -> bool {
    let Some(DartType::Named { name, .. }) = class.superclass.as_ref() else {
        return class.superclass.is_none();
    };
    super::state::state_base(class).is_none()
        && classes
            .get(name)
            .is_some_and(|(_, base)| super::inherit_concrete::is_inheritable(base))
}

/// Whether `class`'s instance methods assign its own (unshadowed) field `field`.
pub(super) fn methods_assign(class: &DartClass, field: &str) -> bool {
    let only: BTreeSet<&str> = [field].into_iter().collect();
    let mut marked = BTreeSet::new();
    let (mut lists, mut assigns) = (BTreeSet::new(), BTreeSet::new());
    for method in class.methods.iter().filter(|m| !m.is_static) {
        if let Some(body) = &method.body {
            let visible = unshadowed_fields(&only, &method.params, body);
            if visible.is_empty() {
                continue;
            }
            scan_fn_body(
                body,
                Some((&class.name, &visible)),
                &mut marked,
                &mut lists,
                &mut assigns,
            );
        }
    }
    !marked.is_empty()
}

fn unshadowed_fields<'a>(
    fields: &BTreeSet<&'a str>,
    params: &[super::ast::DartParam],
    body: &super::ast::DartFnBody,
) -> BTreeSet<&'a str> {
    // In a constructor's body the name of a `this.n` formal is the field.
    let mut locals: BTreeSet<&str> = params
        .iter()
        .filter(|p| !p.initializes_field())
        .map(|p| p.name.as_str())
        .collect();
    if let super::ast::DartFnBody::Block(stmts, _) = body {
        for stmt in stmts {
            if let DartStmt::Vars(vars) = stmt {
                for var in vars {
                    let _ = locals.insert(var.name.as_str());
                }
            }
        }
    }
    fields
        .iter()
        .copied()
        .filter(|name| !locals.contains(name))
        .collect()
}

fn is_list_field(field: &DartField) -> bool {
    if let Some(DartType::Named { name, .. }) = &field.ty {
        return name == "List";
    }
    matches!(field.init, Some(DartExpr::List(..)))
}

fn scan_fn_body(
    body: &super::ast::DartFnBody,
    owner: Option<(&str, &BTreeSet<&str>)>,
    mutable_classes: &mut BTreeSet<String>,
    list_fields: &mut BTreeSet<String>,
    assign_fields: &mut BTreeSet<String>,
) {
    match body {
        super::ast::DartFnBody::Expr(expr) => {
            scan_expr(expr, owner, mutable_classes, list_fields, assign_fields);
        }
        super::ast::DartFnBody::Block(stmts, _) => {
            for stmt in stmts {
                scan_stmt(stmt, owner, mutable_classes, list_fields, assign_fields);
            }
        }
    }
}

fn scan_stmt(
    stmt: &DartStmt,
    owner: Option<(&str, &BTreeSet<&str>)>,
    mutable_classes: &mut BTreeSet<String>,
    list_fields: &mut BTreeSet<String>,
    assign_fields: &mut BTreeSet<String>,
) {
    match stmt {
        DartStmt::Vars(vars) => {
            for var in vars {
                if let Some(init) = &var.init {
                    scan_expr(init, owner, mutable_classes, list_fields, assign_fields);
                }
            }
        }
        DartStmt::Assign { name, value, .. } => {
            mark_if_own_field(owner, name, mutable_classes);
            scan_expr(value, owner, mutable_classes, list_fields, assign_fields);
        }
        DartStmt::MemberAssign { target, value, .. } => {
            if let Some(field) = indexed_own_field(target) {
                mark_if_own_field(owner, field, mutable_classes);
            }
            if let DartExpr::Field {
                target: recv,
                field,
            } = target
            {
                let hidden = owner.is_some_and(|(_, visible)| !visible.contains(field.as_str()));
                if matches!(recv.as_ref(), DartExpr::Ident(n) if n == "this") && !hidden {
                    mark_if_own_field(owner, field, mutable_classes);
                } else {
                    let _ = assign_fields.insert(field.clone());
                }
            }
            scan_expr(target, owner, mutable_classes, list_fields, assign_fields);
            scan_expr(value, owner, mutable_classes, list_fields, assign_fields);
        }
        DartStmt::Return(Some(expr), _) | DartStmt::Expr(expr, _) => {
            scan_expr(expr, owner, mutable_classes, list_fields, assign_fields);
        }
        DartStmt::If { cond: expr, .. }
        | DartStmt::ForIn(super::ast::DartForIn { iterable: expr, .. })
        | DartStmt::Switch {
            scrutinee: expr, ..
        } => scan_expr(expr, owner, mutable_classes, list_fields, assign_fields),
        DartStmt::Loop(lp) => {
            for expr in lp.condition.iter().chain(&lp.updates) {
                scan_expr(expr, owner, mutable_classes, list_fields, assign_fields);
            }
        }
        _ => {}
    }
    for nested in stmt.nested_statements() {
        scan_stmt(nested, owner, mutable_classes, list_fields, assign_fields);
    }
}

fn mark_if_own_field(
    owner: Option<(&str, &BTreeSet<&str>)>,
    field: &str,
    mutable_classes: &mut BTreeSet<String>,
) {
    if let Some((cls, fields)) = owner
        && fields.contains(field)
    {
        let _ = mutable_classes.insert(cls.to_owned());
    }
}

/// The field `field[k] = v` or `this.field[k] = v` writes into.
fn indexed_own_field(target: &DartExpr) -> Option<&str> {
    let DartExpr::Index { target, .. } = target else {
        return None;
    };
    match target.as_ref() {
        DartExpr::Ident(field) => Some(field),
        DartExpr::Field { target, field } if matches!(target.as_ref(), DartExpr::Ident(n) if n == "this") => {
            Some(field)
        }
        _ => None,
    }
}

fn scan_expr(
    expr: &DartExpr,
    owner: Option<(&str, &BTreeSet<&str>)>,
    mutable_classes: &mut BTreeSet<String>,
    list_fields: &mut BTreeSet<String>,
    assign_fields: &mut BTreeSet<String>,
) {
    match expr {
        DartExpr::Call { callee, args, .. } => {
            if let DartExpr::Field { target, field } = callee.as_ref()
                && matches!(field.as_str(), "add" | "clear")
            {
                match target.as_ref() {
                    DartExpr::Ident(name) => mark_if_own_field(owner, name, mutable_classes),
                    DartExpr::Field {
                        target: recv,
                        field: f,
                    } => {
                        if matches!(recv.as_ref(), DartExpr::Ident(n) if n == "this") {
                            mark_if_own_field(owner, f, mutable_classes);
                        } else {
                            let _ = list_fields.insert(f.clone());
                        }
                    }
                    _ => {}
                }
            }
            scan_expr(callee, owner, mutable_classes, list_fields, assign_fields);
            for arg in args {
                scan_expr(
                    &arg.value,
                    owner,
                    mutable_classes,
                    list_fields,
                    assign_fields,
                );
            }
        }
        DartExpr::Lambda { body, .. } => {
            scan_fn_body(body, owner, mutable_classes, list_fields, assign_fields);
        }
        // An assignment written as an expression (`(x) => box.held = x`)
        // writes what the same statement writes.
        DartExpr::Assign { .. } => {
            let written = super::parser_stmt::expr_stmt(expr.clone(), Position::default());
            scan_stmt(&written, owner, mutable_classes, list_fields, assign_fields);
        }
        DartExpr::Field { target, .. }
        | DartExpr::RuntimeType { target, .. }
        | DartExpr::Unary {
            operand: target, ..
        }
        | DartExpr::NullCheck(target, _)
        | DartExpr::Cast { expr: target, .. }
        | DartExpr::Is { expr: target, .. }
        | DartExpr::Spread { value: target, .. } => {
            scan_expr(target, owner, mutable_classes, list_fields, assign_fields);
        }
        DartExpr::Binary { left, right, .. }
        | DartExpr::Cascade {
            target: left,
            section: right,
            ..
        }
        | DartExpr::Index {
            target: left,
            index: right,
            ..
        } => {
            scan_expr(left, owner, mutable_classes, list_fields, assign_fields);
            scan_expr(right, owner, mutable_classes, list_fields, assign_fields);
        }
        DartExpr::Ternary {
            cond,
            then_expr,
            else_expr,
        } => {
            scan_expr(cond, owner, mutable_classes, list_fields, assign_fields);
            scan_expr(
                then_expr,
                owner,
                mutable_classes,
                list_fields,
                assign_fields,
            );
            scan_expr(
                else_expr,
                owner,
                mutable_classes,
                list_fields,
                assign_fields,
            );
        }
        _ => {
            for child in literal_children(expr) {
                scan_expr(child, owner, mutable_classes, list_fields, assign_fields);
            }
        }
    }
}

/// The getter accessor kind.
pub(super) const GET: &str = "dartGet";
/// The setter accessor kind.
pub(super) const SET: &str = "dartSet";

/// The accessor `kind` of mutable class `class`'s `field`: per class, so two
/// mutable classes may declare a field of the same name.
pub(super) fn accessor(class: &str, kind: &str, field: &str) -> String {
    format!("{class}_{kind}_{field}")
}

pub(super) fn store_effect_name(class_name: &str) -> String {
    format!("{class_name}_Store")
}

pub(super) fn store_runner_name(class_name: &str) -> String {
    format!("{class_name}_Store_run")
}

/// Whether `C(…)` builds a `C`: Dart gives a class a constructor of its own
/// only while the class declares none.
pub(super) fn has_unnamed_ctor(class: &DartClass) -> bool {
    class.constructors.is_empty() || class.constructors.iter().any(|c| c.named.is_none())
}

pub(super) fn alloc_fn_name(class_name: &str) -> String {
    format!("{class_name}_alloc")
}

pub(super) fn fields_type_name(class_name: &str) -> String {
    format!("{class_name}_Fields")
}

/// The `List<C_Fields>` and `Option<List<C_Fields>>` types a mutable store keeps across entries.
fn store_slot_type(fields_name: &str) -> (String, TypeExpr, TypeExpr) {
    let list_ty = super::synthetic_type(TypeExpr {
        generic_params: vec![TypeExpr::named(fields_name)],
        ..TypeExpr::named("List")
    });
    let slot_ty = super::synthetic_type(TypeExpr {
        generic_params: vec![list_ty.clone()],
        ..TypeExpr::named("Option")
    });
    (format!("Option<List<{fields_name}>>"), list_ty, slot_ty)
}

/// Restores `__store` when `next` holds a saved list, leaving it empty on `None`.
fn store_set_body(pos: Position) -> Expr {
    let restore = Expr::Block {
        statements: vec![Stmt::Assignment {
            name: "__store".to_owned(),
            value: Expr::Identifier("__saved".to_owned()),
            position: Some(pos),
        }],
        value: Some(Box::new(super::lower_expr::unit_expr())),
        position: Some(pos),
    };
    nullable::match_some(
        Expr::Identifier("next".to_owned()),
        "__saved",
        restore,
        super::lower_expr::unit_expr(),
    )
}

fn store_effect_stmt(eff: &str, fields_name: &str, slot_str: &str, pos: Position) -> Stmt {
    Stmt::Effect {
        stage: Stage::Dynamic,
        name: eff.to_owned(),
        type_params: Vec::new(),
        operations: vec![
            op_decl("alloc", vec![("init", fields_name)], "int", pos),
            op_decl("read", vec![("id", "int")], &read_type(fields_name), pos),
            op_decl(
                "write",
                vec![("id", "int"), ("next", fields_name)],
                "Unit",
                pos,
            ),
            op_decl("get", Vec::new(), slot_str, pos),
            op_decl("set", vec![("value", slot_str)], "Unit", pos),
        ],
        doc: None,
        position: Some(pos),
    }
}

fn inferred_field_type(field: &DartField) -> Option<DartType> {
    if let Some(ty) = &field.ty {
        return Some(ty.clone());
    }
    if let Some(DartExpr::List(_, _, Some(ty))) = &field.init {
        return Some(ty.clone());
    }
    None
}

use super::state::perform_op;

pub(super) fn op_decl(
    name: &str,
    params: Vec<(&str, &str)>,
    ret: &str,
    pos: Position,
) -> EffectOperation {
    let param_tys: Vec<&str> = params.iter().map(|(_, ty)| *ty).collect();
    let ty = format!("fn({}) -> {ret}", param_tys.join(", "));
    let parameters = params
        .into_iter()
        .map(|(pname, pty)| Parameter {
            name: pname.to_owned(),
            ty: Some(super::synthetic_named(pty)),
            inline_constraint: false,
        })
        .collect();
    EffectOperation {
        name: name.to_owned(),
        mode: OperationMode::default(),
        declared_multiplicity: None,
        replayable: false,
        ty,
        parameters,
        return_type: ret.to_owned(),
        doc: None,
        position: Some(pos),
    }
}

/// The mutable store a class's own fields live in while its members lower.
#[derive(Clone)]
pub(super) struct MutableOwner {
    /// The store class whose accessors read and write the fields.
    pub(super) class: String,
    /// For a vtable subclass ([FLAVOR-DART-CELLS]): the receiver field that
    /// holds the store's handle, and the fields the store holds. `None` when
    /// the receiver is itself the handle and holds every field.
    pub(super) cells: Option<(String, BTreeSet<String>)>,
}

/// The field of the enclosing class that `target` names, and whether it is
/// written out as `this.field`, which no local shadows.
fn own_field(target: &DartExpr) -> Option<(&str, bool)> {
    match target {
        DartExpr::Ident(field) => Some((field, false)),
        DartExpr::Field { target, field } if matches!(target.as_ref(), DartExpr::Ident(id) if id == "this") => {
            Some((field, true))
        }
        _ => None,
    }
}

impl Lowerer<'_> {
    /// The handle and store class of own field `field` when it lives in a
    /// mutable store; `explicit` for `this.field`, which no local shadows.
    pub(super) fn own_mutable_field(&self, field: &str, explicit: bool) -> Option<(Expr, String)> {
        let owner = self.current_mutable.as_ref()?;
        if !self.current_fields.contains(field) || (!explicit && self.is_local(field)) {
            return None;
        }
        let this = Expr::Identifier("this".to_owned());
        match &owner.cells {
            None => Some((this, owner.class.clone())),
            Some((via, held)) => held.contains(field).then(|| {
                let handle = Expr::FieldAccess {
                    target: Box::new(this),
                    field: via.clone(),
                };
                (handle, owner.class.clone())
            }),
        }
    }

    /// A read of own field `field` from its mutable store, `owner.get_field()`;
    /// `explicit` as in [`Self::own_mutable_field`].
    pub(super) fn own_mutable_field_read(&self, field: &str, explicit: bool) -> Option<Expr> {
        let (owner, class) = self.own_mutable_field(field, explicit)?;
        Some(Expr::MethodCall {
            target: Box::new(owner),
            method: accessor(&class, GET, field),
            arguments: Vec::new(),
            named_arguments: Vec::new(),
        })
    }

    pub(super) fn is_mutable_class(&self, name: &str) -> bool {
        self.project
            .is_some_and(|p| p.mutable_classes.contains(name))
    }

    /// Lower a mutable-store class `C` into its handle type, fields record,
    /// `C_Store` effect, `C_alloc`, `C_Store_run`, field getters/setters/list
    /// mutators, and instance methods.
    pub(super) fn lower_mutable_class(&mut self, class: &DartClass) -> Vec<Stmt> {
        self.raises_null_check = true;
        let eff = store_effect_name(&class.name);
        let fields_name = fields_type_name(&class.name);
        let (slot_str, list_ty, slot_ty) = store_slot_type(&fields_name);
        let instance_fields: Vec<&DartField> =
            class.fields.iter().filter(|f| !f.is_static).collect();
        let mut out = vec![
            Stmt::Type {
                name: class.name.clone(),
                type_params: Vec::new(),
                variants: vec![TypeVariant {
                    name: class.name.clone(),
                    fields: vec![TypeField {
                        name: HANDLE_FIELD.to_owned(),
                        ty: "int".to_owned(),
                        constraint: None,
                        effects: None,
                    }],
                }],
                alias: None,
                validation_func: None,
                opaque: false,
                doc: self.doc_before(class.start),
                position: Some(class.pos),
            },
            Stmt::Type {
                name: fields_name.clone(),
                type_params: Vec::new(),
                variants: vec![TypeVariant {
                    name: fields_name.clone(),
                    fields: instance_fields
                        .iter()
                        .map(|f| {
                            let field_ty = super::late_fields::slot_type(
                                super::late_fields::is_late_slot(class, f),
                                inferred_field_type(f),
                            );
                            TypeField {
                                name: f.name.clone(),
                                ty: field_ty
                                    .as_ref()
                                    .map_or_else(|| "any".to_owned(), |t| self.type_string(t)),
                                constraint: None,
                                effects: field_ty
                                    .as_ref()
                                    .is_some_and(|t| self.closes_row(t, &class.type_params))
                                    .then(Vec::new),
                            }
                        })
                        .collect(),
                }],
                alias: None,
                validation_func: None,
                opaque: false,
                doc: None,
                position: Some(class.pos),
            },
            store_effect_stmt(&eff, &fields_name, &slot_str, class.pos),
            self.build_store_runner(class, &eff, &fields_name, list_ty),
            store_reader(
                &class.name,
                &eff,
                &fields_name,
                class.pos,
                self.next_synth_pos(class.pos),
            ),
        ];
        if has_unnamed_ctor(class) {
            out.push(self.build_alloc_fn(class, &eff, &fields_name, &instance_fields));
        }
        out.extend(super::kept_cells::kept_decls(
            &eff,
            &slot_str,
            Some(slot_ty),
            class.pos,
            std::array::from_fn(|_| self.next_synth_pos(class.pos)),
        ));
        for field in &instance_fields {
            self.emit_field_accessors(class, field, &instance_fields, &eff, &fields_name, &mut out);
        }
        self.lower_static_and_named_members(class, &class.name, &mut out);
        self.with_mutable_class_scope(class, &instance_fields, |this| {
            for method in &class.methods {
                if !method.is_static
                    && let Some(stmt) = this.lower_instance_method(class, method)
                {
                    out.push(stmt);
                }
            }
        });
        out
    }

    fn with_mutable_class_scope<T>(
        &mut self,
        class: &DartClass,
        instance_fields: &[&DartField],
        body: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let prev_fields = std::mem::replace(
            &mut self.current_fields,
            instance_fields.iter().map(|f| f.name.clone()).collect(),
        );
        let prev_types = self.install_field_types(&class.fields);
        let prev_mutable = self.current_mutable.replace(MutableOwner {
            class: class.name.clone(),
            cells: None,
        });
        let result = body(self);
        self.current_mutable = prev_mutable;
        self.current_fields = prev_fields;
        self.field_types = prev_types;
        result
    }

    fn build_alloc_handle(
        &mut self,
        class: &DartClass,
        eff: &str,
        fields_name: &str,
        instance_fields: &[&DartField],
        ctor: Option<&super::ast::DartCtor>,
    ) -> Expr {
        let param_names: BTreeSet<String> =
            ctor.map_or_default(|c| c.params.iter().map(|p| p.name.clone()).collect());
        let init_map: BTreeMap<&str, &DartExpr> = ctor.map_or_default(|c| {
            c.initializers
                .iter()
                .filter_map(super::lower_init::field_initializer)
                .collect()
        });
        let field_assigns: Vec<FieldAssignment> = instance_fields
            .iter()
            .map(|f| {
                let value = if let Some(expr) = init_map.get(f.name.as_str()) {
                    self.lower_typed_value(expr, f.ty.as_ref())
                } else if param_names.contains(&f.name) {
                    Expr::Identifier(f.name.clone())
                } else if let Some(init) = &f.init {
                    self.lower_typed_value(init, f.ty.as_ref())
                } else {
                    nullable::null_expr()
                };
                FieldAssignment {
                    name: f.name.clone(),
                    value,
                }
            })
            .collect();
        let alloc_pos = self.next_synth_pos(class.pos);
        let id_expr = perform_op(
            eff,
            "alloc",
            vec![Expr::TypeConstructor {
                name: fields_name.to_owned(),
                type_args: Vec::new(),
                fields: field_assigns,
            }],
            alloc_pos,
        );
        super::lower_forms::single_field_ctor(&class.name, HANDLE_FIELD, id_expr)
    }

    pub(super) fn lower_mutable_ctor_body(
        &mut self,
        class: &DartClass,
        ctor: &super::ast::DartCtor,
    ) -> Expr {
        let eff = store_effect_name(&class.name);
        let fields_name = fields_type_name(&class.name);
        let instance_fields: Vec<&DartField> =
            class.fields.iter().filter(|f| !f.is_static).collect();
        let handle =
            self.build_alloc_handle(class, &eff, &fields_name, &instance_fields, Some(ctor));
        let Some(body) = &ctor.body else {
            return handle;
        };
        // In the body `n` of a `this.n` formal is the field: Dart scopes the formal
        // itself to the initializer list.
        let outside = self.bindings.clone();
        for formal in ctor.params.iter().filter(|p| p.initializes_field()) {
            drop(self.bindings.remove(&formal.name));
        }
        let run = self.with_mutable_class_scope(class, &instance_fields, |this| {
            this.lower_fn_body(body, false)
        });
        self.bindings = outside;
        Expr::Block {
            statements: vec![
                Stmt::Let {
                    name: "this".to_owned(),
                    mutable: false,
                    ty: Some(super::synthetic_named(&class.name)),
                    value: handle,
                    doc: None,
                    position: Some(ctor.pos),
                },
                Stmt::Expr {
                    value: run,
                    doc: None,
                    position: Some(ctor.pos),
                },
            ],
            value: Some(Box::new(Expr::Identifier("this".to_owned()))),
            position: Some(ctor.pos),
        }
    }

    fn build_alloc_fn(
        &mut self,
        class: &DartClass,
        eff: &str,
        fields_name: &str,
        instance_fields: &[&DartField],
    ) -> Stmt {
        let ctor = class.constructors.iter().find(|c| c.named.is_none());
        let params: Vec<Parameter> = ctor.map_or_default(|c| {
            c.params
                .iter()
                .map(|p| {
                    let ty = p.ty.clone().or_else(|| {
                        instance_fields
                            .iter()
                            .find(|f| f.name == p.name)
                            .and_then(|f| inferred_field_type(f))
                    });
                    Parameter {
                        name: p.name.clone(),
                        ty: ty
                            .as_ref()
                            .map(|t| super::synthetic_type(self.lower_type(t))),
                        inline_constraint: false,
                    }
                })
                .collect()
        });
        let prev_bindings = if let Some(c) = ctor {
            let resolved = super::hierarchy::resolve_ctor_params(&c.params, &class.fields);
            self.install_parameter_types(&resolved)
        } else {
            self.bindings.clone()
        };
        let body = if let Some(c) = ctor
            && c.is_factory
            && let Some(factory_body) = &c.body
        {
            self.lower_fn_body(factory_body, false)
        } else if let Some(c) = ctor {
            self.lower_mutable_ctor_body(class, c)
        } else {
            self.build_alloc_handle(class, eff, fields_name, instance_fields, None)
        };
        self.bindings = prev_bindings;
        Stmt::Function {
            name: alloc_fn_name(&class.name),
            type_params: Vec::new(),
            parameters: params,
            return_type: Some(super::synthetic_named(&class.name)),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body,
            doc: None,
            position: Some(class.pos),
        }
    }

    fn build_store_runner(
        &mut self,
        class: &DartClass,
        eff: &str,
        fields_name: &str,
        list_ty: TypeExpr,
    ) -> Stmt {
        let handler_pos = self.next_synth_pos(class.pos);
        let lambda_pos = self.next_synth_pos(class.pos);
        let store_pos = self.next_synth_pos(class.pos);
        let alloc_id_pos = self.next_synth_pos(class.pos);
        let alloc_body = store_alloc_body(class.pos, alloc_id_pos);
        let read_body = positional_call(
            "listGet",
            vec![
                Expr::Identifier("__store".to_owned()),
                Expr::Identifier("id".to_owned()),
            ],
        );
        let update_lambda = store_update_lambda(fields_name, &list_ty, class.pos, lambda_pos);
        let write_body = Expr::Block {
            statements: vec![Stmt::Assignment {
                name: "__store".to_owned(),
                value: positional_call(
                    "foldList",
                    vec![
                        Expr::Identifier("__store".to_owned()),
                        Expr::List(Vec::new(), Some(class.pos)),
                        update_lambda,
                    ],
                ),
                position: Some(class.pos),
            }],
            value: None,
            position: Some(class.pos),
        };
        let body = Expr::Block {
            statements: vec![Stmt::Let {
                name: "__store".to_owned(),
                mutable: true,
                ty: Some(list_ty),
                value: Expr::List(Vec::new(), Some(store_pos)),
                doc: None,
                position: Some(store_pos),
            }],
            value: Some(Box::new(Expr::Handler {
                stage: Stage::Dynamic,
                effect: eff.to_owned(),
                arms: vec![
                    HandlerArm {
                        operation: "alloc".to_owned(),
                        params: vec!["init".to_owned()],
                        body: alloc_body,
                        position: Some(class.pos),
                    },
                    HandlerArm {
                        operation: "read".to_owned(),
                        params: vec!["id".to_owned()],
                        body: read_body,
                        position: Some(class.pos),
                    },
                    HandlerArm {
                        operation: "write".to_owned(),
                        params: vec!["id".to_owned(), "next".to_owned()],
                        body: write_body,
                        position: Some(class.pos),
                    },
                    HandlerArm {
                        operation: "get".to_owned(),
                        params: Vec::new(),
                        body: nullable::some_expr(Expr::Identifier("__store".to_owned())),
                        position: Some(class.pos),
                    },
                    HandlerArm {
                        operation: "set".to_owned(),
                        params: vec!["next".to_owned()],
                        body: store_set_body(class.pos),
                        position: Some(class.pos),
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
            position: Some(class.pos),
        };
        runner_fn(store_runner_name(&class.name), body, class.pos)
    }

    fn emit_field_accessors(
        &mut self,
        class: &DartClass,
        field: &DartField,
        all_fields: &[&DartField],
        eff: &str,
        fields_name: &str,
        out: &mut Vec<Stmt>,
    ) {
        let field_ty = inferred_field_type(field);
        let late = super::late_fields::is_late_slot(class, field);
        let this_id = super::lower_forms::field_access_ident("this", HANDLE_FIELD);
        let mut getter = super::lower_forms::plain_fn(
            accessor(&class.name, GET, &field.name),
            Vec::new(),
            vec![super::lower_forms::param(
                "this",
                Some(TypeExpr::named(&class.name)),
            )],
            field_ty.as_ref().map(|t| self.lower_type(t)),
            super::late_fields::read(
                late,
                Expr::FieldAccess {
                    target: Box::new(positional_call(
                        &store_reader_name(&class.name),
                        vec![this_id.clone()],
                    )),
                    field: field.name.clone(),
                },
                &field.name,
            ),
            Some(field.pos),
        );
        if let Stmt::Function { doc, .. } = &mut getter {
            *doc = self.doc_above_line(field.pos.line);
        }
        out.push(getter);
        let set_write_pos = self.next_synth_pos(field.pos);
        out.push(Self::build_update_fn(
            class,
            accessor(&class.name, SET, &field.name),
            Some(Parameter {
                name: "value".to_owned(),
                ty: field_ty
                    .as_ref()
                    .map(|t| super::synthetic_type(self.lower_type(t))),
                inline_constraint: false,
            }),
            &field.name,
            &super::late_fields::write(late, Expr::Identifier("value".to_owned())),
            all_fields,
            eff,
            fields_name,
            set_write_pos,
            field.pos,
        ));
        if let Some(elem_ty) = field_ty
            .as_ref()
            .and_then(super::stdlib_methods::list_element_of)
        {
            let add_write_pos = self.next_synth_pos(field.pos);
            let appended = super::late_fields::appended(late, &field.name);
            out.push(Self::build_update_fn(
                class,
                accessor(&class.name, "dartAdd", &field.name),
                Some(Parameter {
                    name: "item".to_owned(),
                    ty: Some(super::synthetic_type(self.lower_type(elem_ty))),
                    inline_constraint: false,
                }),
                &field.name,
                &appended,
                all_fields,
                eff,
                fields_name,
                add_write_pos,
                field.pos,
            ));
            self.emit_clear_accessor(
                class,
                field,
                all_fields,
                eff,
                fields_name,
                &super::late_fields::write(late, Expr::List(Vec::new(), Some(field.pos))),
                out,
            );
        } else if matches!(
            field_ty.as_ref().map(DartType::non_nullable),
            Some(DartType::Named { name, .. })
                if matches!(name.as_str(), "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap")
        ) {
            self.emit_clear_accessor(
                class,
                field,
                all_fields,
                eff,
                fields_name,
                &super::late_fields::write(late, Expr::Map(Vec::new())),
                out,
            );
        }
    }

    #[expect(clippy::too_many_arguments)]
    fn emit_clear_accessor(
        &mut self,
        class: &DartClass,
        field: &DartField,
        all_fields: &[&DartField],
        eff: &str,
        fields_name: &str,
        empty_value: &Expr,
        out: &mut Vec<Stmt>,
    ) {
        let clr_write_pos = self.next_synth_pos(field.pos);
        out.push(Self::build_update_fn(
            class,
            accessor(&class.name, "dartClear", &field.name),
            None,
            &field.name,
            empty_value,
            all_fields,
            eff,
            fields_name,
            clr_write_pos,
            field.pos,
        ));
    }

    #[expect(clippy::too_many_arguments)]
    fn build_update_fn(
        class: &DartClass,
        fn_name: String,
        extra_param: Option<Parameter>,
        target_field: &str,
        replacement: &Expr,
        all_fields: &[&DartField],
        eff: &str,
        fields_name: &str,
        write_pos: Position,
        pos: Position,
    ) -> Stmt {
        let this_id = super::lower_forms::field_access_ident("this", HANDLE_FIELD);
        let mut params = vec![super::lower_forms::param(
            "this",
            Some(TypeExpr::named(&class.name)),
        )];
        if let Some(p) = extra_param {
            params.push(p);
        }
        let assigns: Vec<FieldAssignment> = all_fields
            .iter()
            .map(|f| FieldAssignment {
                name: f.name.clone(),
                value: if f.name == target_field {
                    replacement.clone()
                } else {
                    super::lower_forms::field_access_ident("__cur", &f.name)
                },
            })
            .collect();
        let body = Expr::Block {
            statements: vec![
                super::lower_forms::let_stmt(
                    "__cur",
                    positional_call(&store_reader_name(&class.name), vec![this_id.clone()]),
                    Some(pos),
                ),
                Stmt::Expr {
                    value: perform_op(
                        eff,
                        "write",
                        vec![
                            this_id,
                            Expr::TypeConstructor {
                                name: fields_name.to_owned(),
                                type_args: Vec::new(),
                                fields: assigns,
                            },
                        ],
                        write_pos,
                    ),
                    doc: None,
                    position: Some(pos),
                },
            ],
            value: None,
            position: Some(pos),
        };
        super::lower_forms::plain_fn(
            fn_name,
            Vec::new(),
            params,
            Some(TypeExpr::named("Unit")),
            body,
            Some(pos),
        )
    }

    /// Lower a constructor call `C(...)` for a mutable-store class to
    /// `C_alloc(...)`, its arguments in the unnamed constructor's parameter
    /// order (named ones included), with defaults for those left out.
    pub(super) fn lower_mutable_ctor_call(&mut self, name: &str, args: &[DartArg]) -> Option<Expr> {
        if !self.is_mutable_class(name) {
            return None;
        }
        let ctor = self.ctors.get(name)?.clone();
        let (_, class) = self.project?.classes.get(name)?;
        let params = class
            .constructors
            .iter()
            .find(|c| c.named.is_none())
            .map_or_else(Vec::new, |c| {
                super::hierarchy::resolve_ctor_params(&c.params, &class.fields)
            });
        // Each argument lowers against its parameter's type, so a plain value
        // reaches a nullable `this.x` as Dart lifts it (#743).
        let param_type = |key: &str| {
            params
                .iter()
                .find(|p| p.name == key)
                .and_then(|p| p.ty.clone())
        };
        let mut by_name: BTreeMap<String, Expr> = BTreeMap::new();
        let mut pos_idx = 0;
        for arg in args {
            let key = super::lower_forms::arg_key(arg, &ctor.positional, &mut pos_idx);
            let value = self.lower_typed_value(&arg.value, param_type(&key).as_ref());
            drop(by_name.insert(key, value));
        }
        for (def_name, def_expr) in &ctor.defaults {
            if !by_name.contains_key(def_name) {
                let value = self.lower_typed_value(def_expr, param_type(def_name).as_ref());
                drop(by_name.insert(def_name.clone(), value));
            }
        }
        let ordered: Vec<Expr> = params
            .iter()
            .filter_map(|p| by_name.remove(&p.name))
            .collect();
        Some(Expr::Call {
            function: Box::new(Expr::Identifier(alloc_fn_name(name))),
            arguments: ordered,
            named_arguments: Vec::new(),
        })
    }

    fn mutable_field_owner_class(&self, target: &DartExpr, field: &str) -> Option<String> {
        let DartType::Named { name, args, .. } = self.expression_type_hint(target)? else {
            return None;
        };
        if !args.is_empty() || !self.is_mutable_class(&name) {
            return None;
        }
        let (_, cls) = self.project?.classes.get(&name)?;
        cls.fields
            .iter()
            .any(|f| !f.is_static && f.name == field)
            .then_some(name)
    }

    /// Lower `obj.field` on a mutable-store class instance to `obj.__get_field()`;
    /// `this.field` reads the enclosing class's own store.
    pub(super) fn lower_mutable_field_read(
        &mut self,
        target: &DartExpr,
        field: &str,
    ) -> Option<Expr> {
        if matches!(target, DartExpr::Ident(name) if name == "this") {
            return self.own_mutable_field_read(field, true);
        }
        let name = self.mutable_field_owner_class(target, field)?;
        let method = accessor(&name, GET, field);
        self.record_member_import(&name, &method);
        Some(Expr::MethodCall {
            target: Box::new(self.lower_expr(target)),
            method,
            arguments: Vec::new(),
            named_arguments: Vec::new(),
        })
    }

    pub(super) fn record_member_import(&mut self, class_name: &str, member: &str) {
        let Some((ns, module)) = self
            .project
            .and_then(|p| p.class_modules.get(class_name))
            .cloned()
        else {
            return;
        };
        if self.namespace.as_deref() == Some(ns.as_str())
            && self.module.as_deref() == Some(module.as_str())
        {
            return;
        }
        let _ = self
            .member_imports
            .insert(((ns, module), member.to_owned()));
    }

    /// Lower `obj.listField.add(x)` / `listField.add(x)` / `this.listField.add(x)` /
    /// `.clear()` on a mutable-store class.
    pub(super) fn lower_mutable_list_call(
        &mut self,
        target: &DartExpr,
        method: &str,
        args: &[DartArg],
    ) -> Option<Expr> {
        let kind = match method {
            "add" if matches!(args, [only] if only.name.is_none()) => "dartAdd",
            "clear" if args.is_empty() => "dartClear",
            _ => return None,
        };
        let (owner_expr, field_name, owner_class, external) = match (own_field(target), target) {
            (Some((field, explicit)), _) => {
                let (owner, cls) = self.own_mutable_field(field, explicit)?;
                (owner, field, cls, false)
            }
            (
                None,
                DartExpr::Field {
                    target: recv,
                    field,
                },
            ) => {
                let DartType::Named {
                    name, args: targs, ..
                } = self.expression_type_hint(recv)?
                else {
                    return None;
                };
                if !targs.is_empty()
                    || !self.is_mutable_class(&name)
                    || !self.is_list_field(&name, field)
                {
                    return None;
                }
                (self.lower_expr(recv), field.as_str(), name, true)
            }
            _ => return None,
        };
        if !self.is_list_field(&owner_class, field_name) {
            return None;
        }
        let lowered_args = match args {
            [first, ..] if kind == "dartAdd" => vec![self.lower_expr(&first.value)],
            _ if kind == "dartAdd" => return None,
            _ => Vec::new(),
        };
        let full_method = accessor(&owner_class, kind, field_name);
        if external {
            self.record_member_import(&owner_class, &full_method);
        }
        Some(Expr::MethodCall {
            target: Box::new(owner_expr),
            method: full_method,
            arguments: lowered_args,
            named_arguments: Vec::new(),
        })
    }

    /// Whether `class` declares `field` as a `List`, so `field.add(x)` is the
    /// collection's own `add`, not a method of the field's class (#768).
    fn is_list_field(&self, class: &str, field: &str) -> bool {
        self.project
            .and_then(|p| p.classes.get(class))
            .and_then(|(_, cls)| cls.fields.iter().find(|f| !f.is_static && f.name == field))
            .is_some_and(|f| match &f.ty {
                Some(ty) => matches!(ty, DartType::Named { name, .. } if name == "List"),
                None => !matches!(
                    &f.init,
                    Some(DartExpr::Call { callee, .. })
                        if matches!(callee.as_ref(), DartExpr::Ident(n)
                            if self.project.is_some_and(|p| p.classes.contains_key(n)))
                ),
            })
    }

    pub(super) fn resolve_mutable_field_target(
        &mut self,
        target: &DartExpr,
    ) -> Option<(Expr, String, String)> {
        match target {
            DartExpr::Ident(field) => {
                let (owner, class) = self.own_mutable_field(field, false)?;
                Some((owner, field.clone(), class))
            }
            DartExpr::Field {
                target: recv,
                field,
            } => {
                if matches!(recv.as_ref(), DartExpr::Ident(id) if id == "this") {
                    let (owner, class) = self.own_mutable_field(field, true)?;
                    return Some((owner, field.clone(), class));
                }
                let name = self.mutable_field_owner_class(recv, field)?;
                Some((self.lower_expr(recv), field.clone(), name))
            }
            _ => None,
        }
    }

    /// Lower `obj.field = value` on a mutable-store class instance to `obj.dartSet_field(value)`.
    pub(super) fn lower_mutable_field_assign(
        &mut self,
        target: &DartExpr,
        value: &DartExpr,
    ) -> Option<Expr> {
        let (owner_expr, field_name, owner_class) = self.resolve_mutable_field_target(target)?;
        let setter = accessor(&owner_class, SET, &field_name);
        self.record_member_import(&owner_class, &setter);
        let field_hint = self.expression_type_hint(target);
        Some(Expr::MethodCall {
            target: Box::new(owner_expr),
            method: setter,
            arguments: vec![self.lower_typed_value(value, field_hint.as_ref())],
            named_arguments: Vec::new(),
        })
    }

    /// Lower `obj.field op= value` on a mutable-store class instance (evaluating receiver once).
    pub(super) fn lower_mutable_field_compound_assign(
        &mut self,
        target: &DartExpr,
        op: &str,
        value: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        let (owner_expr, field_name, owner_class) = self.resolve_mutable_field_target(target)?;
        let getter = accessor(&owner_class, GET, &field_name);
        let setter = accessor(&owner_class, SET, &field_name);
        self.record_member_import(&owner_class, &getter);
        self.record_member_import(&owner_class, &setter);
        let recv_name = "__dart#mut_recv";
        let current = Expr::MethodCall {
            target: Box::new(Expr::Identifier(recv_name.to_owned())),
            method: getter,
            arguments: Vec::new(),
            named_arguments: Vec::new(),
        };
        let value_hint = self.expression_type_hint(value);
        let field_hint = self.expression_type_hint(target);
        let next = super::lower_forms::apply_compound_op(
            op,
            field_hint.as_ref(),
            value_hint.as_ref(),
            current,
            self.lower_expr(value),
            pos,
        );
        let write = Expr::MethodCall {
            target: Box::new(Expr::Identifier(recv_name.to_owned())),
            method: setter,
            arguments: vec![next],
            named_arguments: Vec::new(),
        };
        Some(self.let_block(recv_name, owner_expr, write, pos))
    }

    pub(super) fn next_synth_pos(&mut self, base: Position) -> Position {
        self.synth_seq = self.synth_seq.saturating_add(1);
        Position {
            line: base.line.max(1),
            column: 200_000_u32.saturating_add(self.synth_seq),
        }
    }
}

/// The handlers a program's entry runs under: every `C_Store_run` of a
/// mutable-store class, static cell and `State` scope of the batch, each with
/// the import that names it from another library.
#[derive(Debug, Default)]
pub struct EntryHandlers {
    runners: Vec<(Option<Stmt>, String)>,
    /// Whether no Dart source is the entry, so another flavor's `main` is.
    wraps_main: bool,
}

impl EntryHandlers {
    /// The function another flavor calls at a boundary the host enters, such
    /// as a C export: `dartRun (\() => work)` runs `work` under every handler
    /// a Dart `main` runs under, and hands back what it answers.
    /// Implements [FLAVOR-DART-ENTRY].
    pub const RUNNER: &'static str = "dartRun";

    /// Prepares the sources no Dart file declares, each with whether it is
    /// the entry. An entry's `main` runs under these handlers as a Dart
    /// `main` does and keeps its result. A namespace whose code calls
    /// [`Self::RUNNER`] is given it once, unless it declares its own; a
    /// source that names no namespace is in `default_namespace` (#703).
    pub fn install<'a>(
        &self,
        sources: impl IntoIterator<Item = (&'a mut osprey_ast::Program, bool)>,
        default_namespace: &str,
    ) {
        let label = |program: &osprey_ast::Program| {
            namespace_label(&program.statements).unwrap_or_else(|| default_namespace.to_owned())
        };
        let mut sources: Vec<_> = sources.into_iter().collect();
        // Process entry sources first so a namespace shared with siblings declares `dartRun` (and
        // its kept file-scope cells) in the entry source rather than a non-entry sibling.
        sources.sort_by_key(|(_, entry)| !*entry);
        let mut declared: BTreeSet<String> = sources
            .iter()
            .filter(|(program, _)| home_declares_runner(&program.statements))
            .map(|(program, _)| label(program))
            .collect();
        for (program, entry) in &mut sources {
            let declare = calls_runner(program) && declared.insert(label(program));
            let wrap = *entry && self.wraps_main && !self.runners.is_empty();
            if declare || wrap {
                let entry = *entry;
                in_home(&mut program.statements, &|home| {
                    self.prepare(home, declare, wrap, entry);
                });
            }
        }
    }

    /// Wraps the entry's `main` (`wrap`) and declares `dartRun` (`declare`); an entry's `dartRun`
    /// keeps every Dart cell between calls ([FLAVOR-DART-KEPT-CELLS]).
    fn prepare(&self, home: &mut Vec<Stmt>, declare: bool, wrap: bool, entry: bool) {
        let main = home.iter_mut().find_map(|stmt| match stmt {
            Stmt::Function { name, body, .. } if wrap && name == "main" => Some(body),
            _ => None,
        });
        if main.is_none() && !declare {
            return;
        }
        let mut helpers = Vec::new();
        let names = self
            .runners
            .iter()
            .map(|(_, runner)| runner.clone())
            .collect();
        let runners = runner_groups::group(
            &mut helpers,
            names,
            if declare { Self::RUNNER } else { "main" },
        );
        if let Some(body) = main {
            wrap_in_runners(body, runners.iter(), None);
        }
        home.extend(helpers);
        if declare {
            let pos = Position {
                line: 1,
                column: 219_999,
            };
            let kept = if entry { self.runners.as_slice() } else { &[] };
            let mut body = super::kept_cells::loaded_work(kept, pos);
            wrap_in_runners(&mut body, runners.iter(), None);
            let body = super::kept_cells::keeping(kept, body, pos);
            drop(home.splice(0..0, super::kept_cells::entry_decls(kept, pos)));
            home.push(runner_fn(Self::RUNNER.to_owned(), body, pos));
        }
        let imports = self.runners.iter().filter_map(|(import, _)| import.clone());
        drop(home.splice(0..0, imports));
    }
}

/// Whether a program calls [`EntryHandlers::RUNNER`] by its bare name.
fn calls_runner(program: &osprey_ast::Program) -> bool {
    struct Calls(bool);
    impl osprey_ast::AstVisitor for Calls {
        fn expression(&mut self, expression: &Expr) {
            self.0 |= matches!(expression, Expr::Identifier(name) if name == EntryHandlers::RUNNER);
        }
    }
    let mut calls = Calls(false);
    osprey_ast::walk_program(program, &mut calls);
    calls.0
}

/// Whether a source's namespace declares [`EntryHandlers::RUNNER`] itself; one
/// a module of it declares is that module's own.
fn home_declares_runner(statements: &[Stmt]) -> bool {
    let nested = statements.iter().find_map(|stmt| match stmt {
        Stmt::Namespace { body, .. } => Some(home_declares_runner(body)),
        _ => None,
    });
    nested.unwrap_or_else(|| {
        statements.iter().any(
            |stmt| matches!(stmt, Stmt::Function { name, .. } if name == EntryHandlers::RUNNER),
        )
    })
}

/// The namespace a source names for its declarations.
fn namespace_label(statements: &[Stmt]) -> Option<String> {
    statements.iter().find_map(|stmt| match stmt {
        Stmt::Namespace { name, .. } => Some(name.label().to_owned()),
        _ => None,
    })
}

/// Runs `apply` on the statements a source's namespace holds: its namespace
/// body, or the top level when it names none.
fn in_home(statements: &mut Vec<Stmt>, apply: &dyn Fn(&mut Vec<Stmt>)) {
    for stmt in statements.iter_mut() {
        if let Stmt::Namespace { body, .. } = stmt {
            return in_home(body, apply);
        }
    }
    apply(statements);
}

/// Wrap the Dart entry `main()` in every `C_Store_run` handler needed by
/// mutable-store classes and every `State` scope across all project
/// libraries. Returns the runners, and whether no Dart source is the entry,
/// so the entry is another flavor's.
pub(super) fn install_store_handlers(
    outputs: &mut [Parsed],
    sources: &[(&str, Option<DartLibrary<'_>>)],
    index: &ProjectIndex,
) -> (Vec<(Option<Stmt>, String)>, bool) {
    let mut runners: Vec<(Option<Stmt>, String)> = Vec::new();
    for output in outputs.iter() {
        let statements = &output.program.statements;
        let stores = index.mutable_classes.iter().map(|c| store_runner_name(c));
        let statics = index
            .mutable_statics
            .iter()
            .map(|(class, field)| super::static_cells::static_cell_runner(class, field));
        let states = index
            .classes
            .values()
            .filter(|(_, class)| super::state::state_base(class).is_some())
            .map(|(_, class)| super::state_cells::scope_name(&class.name));
        for runner in stores.chain(statics).chain(states) {
            if let Some(home) = runner_home(statements, &runner) {
                let import = match home {
                    RunnerHome::TopLevel => None,
                    RunnerHome::Module(target) => Some(member_import(target, &runner)),
                };
                runners.push((import, runner));
            }
        }
    }
    let Some(entry) = find_entry_index(outputs, sources) else {
        return (runners, true);
    };
    let entry_lib = sources.get(entry).and_then(|(_, l)| *l);
    if let Some(output) = outputs.get_mut(entry)
        && !runners.is_empty()
    {
        let (imports, runner_names): (Vec<_>, Vec<_>) = runners.iter().cloned().unzip();
        wrap_main_with_runners(&mut output.program.statements, entry_lib, runner_names);
        let imports = imports.into_iter().flatten();
        drop(output.program.statements.splice(0..0, imports));
    }
    (runners, false)
}

impl EntryHandlers {
    pub(super) fn new((runners, wraps_main): (Vec<(Option<Stmt>, String)>, bool)) -> Self {
        Self {
            runners,
            wraps_main,
        }
    }
}

fn member_import(target: osprey_ast::ImportTarget, member: &str) -> Stmt {
    Stmt::Import(osprey_ast::ImportDecl {
        target,
        selection: osprey_ast::ImportSelection::Members(vec![osprey_ast::ImportMember {
            name: member.to_owned(),
            alias: None,
        }]),
        alias: None,
        position: None,
    })
}

pub(super) fn find_entry_index(
    outputs: &[Parsed],
    sources: &[(&str, Option<DartLibrary<'_>>)],
) -> Option<usize> {
    if let Some(pos) = sources
        .iter()
        .position(|(_, lib)| lib.is_some_and(|lib| lib.entry == Some(true)))
    {
        return Some(pos);
    }
    outputs.iter().zip(sources).position(|(output, (_, lib))| {
        lib.is_none()
            && output
                .program
                .statements
                .iter()
                .any(|s| matches!(s, Stmt::Function { name, .. } if name == "main"))
    })
}

enum RunnerHome {
    TopLevel,
    Module(osprey_ast::ImportTarget),
}

/// Where the runner `target` is declared: `None` when it is not here,
/// `TopLevel` at this file's own top level, else `Module` to import it from.
fn runner_home(statements: &[Stmt], target: &str) -> Option<RunnerHome> {
    let declares = |stmt: &Stmt| matches!(stmt, Stmt::Function { name, .. } if name == target);
    statements.iter().find_map(|stmt| match stmt {
        Stmt::Namespace { name, body, .. } => body.iter().find_map(|inner| match inner {
            Stmt::Module { path, body, .. }
                if body.iter().any(|item| declares(item.declaration.as_ref())) =>
            {
                Some(RunnerHome::Module(osprey_ast::ImportTarget {
                    namespace: name.clone(),
                    path: path.clone(),
                }))
            }
            _ => None,
        }),
        _ => declares(stmt).then_some(RunnerHome::TopLevel),
    })
}

fn wrap_main_with_runners(
    statements: &mut Vec<Stmt>,
    entry_lib: Option<DartLibrary<'_>>,
    runners: Vec<String>,
) {
    if let Some(lib) = entry_lib {
        let ns = lib.namespace();
        for stmt in statements {
            if let Stmt::Namespace { name, body, .. } = stmt
                && name.label() == ns
            {
                wrap_main_in_slice(body, runners);
                return;
            }
        }
    } else {
        wrap_main_in_slice(statements, runners);
    }
}

fn unwrap_entry_handlers(expr: &mut Expr) -> &mut Expr {
    if matches!(expr, Expr::Handler { effect, .. } if effect.contains("DartError"))
        && let Expr::Handler { body, .. } = expr
    {
        return unwrap_entry_handlers(body.as_mut());
    }
    expr
}

fn wrap_main_in_slice(statements: &mut Vec<Stmt>, runners: Vec<String>) {
    let runners = runner_groups::group(statements, runners, "main");
    for stmt in statements {
        if let Stmt::Function { name, body, .. } = stmt
            && name == "main"
        {
            wrap_in_runners(
                unwrap_entry_handlers(body),
                runners.iter(),
                Some(&super::synthetic_named("Unit")),
            );
            return;
        }
    }
}

/// What a store's `read` answers: the fields a handle names, or the list
/// fault for a handle the store never minted.
fn read_type(fields_name: &str) -> String {
    format!("Result<{fields_name}, IndexOutOfBounds>")
}

fn store_reader_name(class_name: &str) -> String {
    format!("{class_name}_Store_at")
}

/// `C_Store_at(id)`: the fields object `id` names. The code that reads a
/// handle its store never minted throws there, so a store runner performs
/// nothing of its own (#703).
fn store_reader(
    class: &str,
    eff: &str,
    fields_name: &str,
    pos: Position,
    read_pos: Position,
) -> Stmt {
    let body = super::lower_forms::match_result(
        perform_op(
            eff,
            "read",
            vec![Expr::Identifier("id".to_owned())],
            read_pos,
        ),
        vec!["value".to_owned()],
        Expr::Identifier("value".to_owned()),
        nullable::raise_error("Invalid mutable object handle"),
    );
    super::lower_forms::plain_fn(
        store_reader_name(class),
        Vec::new(),
        vec![super::lower_forms::param(
            "id",
            Some(TypeExpr::named("int")),
        )],
        Some(super::synthetic_named(fields_name)),
        body,
        Some(pos),
    )
}

fn store_alloc_body(pos: Position, id_pos: Position) -> Expr {
    Expr::Block {
        statements: vec![
            Stmt::Let {
                name: "__id".to_owned(),
                mutable: false,
                ty: None,
                value: positional_call("listLength", vec![Expr::Identifier("__store".to_owned())]),
                doc: None,
                position: Some(id_pos),
            },
            Stmt::Assignment {
                name: "__store".to_owned(),
                value: positional_call(
                    "listAppend",
                    vec![
                        Expr::Identifier("__store".to_owned()),
                        Expr::Identifier("init".to_owned()),
                    ],
                ),
                position: Some(pos),
            },
        ],
        value: Some(Box::new(Expr::Identifier("__id".to_owned()))),
        position: Some(pos),
    }
}

fn store_update_lambda(
    fields_name: &str,
    list_ty: &TypeExpr,
    pos: Position,
    lambda_pos: Position,
) -> Expr {
    Expr::Lambda {
        parameters: vec![
            Parameter {
                name: "__acc".to_owned(),
                ty: Some(list_ty.clone()),
                inline_constraint: false,
            },
            Parameter {
                name: "__item".to_owned(),
                ty: Some(super::synthetic_named(fields_name)),
                inline_constraint: false,
            },
        ],
        return_type: Some(list_ty.clone()),
        body: Box::new(Expr::Match {
            value: Box::new(Expr::Binary {
                op: "==".to_owned(),
                left: Box::new(positional_call(
                    "listLength",
                    vec![Expr::Identifier("__acc".to_owned())],
                )),
                right: Box::new(Expr::Identifier("id".to_owned())),
                position: Some(pos),
            }),
            arms: [(true, "next"), (false, "__item")]
                .into_iter()
                .map(|(flag, elem)| MatchArm {
                    pattern: Pattern::Literal(Box::new(Expr::Bool(flag))),
                    body: positional_call(
                        "listAppend",
                        vec![
                            Expr::Identifier("__acc".to_owned()),
                            Expr::Identifier(elem.to_owned()),
                        ],
                    ),
                })
                .collect(),
        }),
        position: Some(lambda_pos),
    }
}

/// `target` run inside each of `runners`, the first outermost, as work of
/// type `result` (inferred when `None`).
fn wrap_in_runners<'a>(
    target: &mut Expr,
    runners: impl DoubleEndedIterator<Item = &'a String>,
    result: Option<&TypeExpr>,
) {
    *target = runners
        .rev()
        .enumerate()
        .fold(target.clone(), |inner, (idx, runner)| {
            let col = 220_000_u32.saturating_add(u32::try_from(idx).unwrap_or(0));
            Expr::Call {
                function: Box::new(Expr::Identifier(runner.clone())),
                arguments: vec![Expr::Lambda {
                    parameters: Vec::new(),
                    return_type: result.cloned(),
                    body: Box::new(inner),
                    position: Some(Position {
                        line: 1,
                        column: col,
                    }),
                }],
                named_arguments: Vec::new(),
            }
        });
}

/// `name<T>(work: () -> T) -> T = body`: an entry handler runner, which
/// hands back what `work` answers so any entry can run under it.
pub(super) fn runner_fn(name: String, body: Expr, pos: Position) -> Stmt {
    super::lower_forms::plain_fn(
        name,
        vec![osprey_ast::TypeParam {
            name: "T".to_owned(),
            variance: osprey_ast::Variance::Invariant,
        }],
        vec![super::lower_forms::param(
            "work",
            Some(TypeExpr::named("() -> T")),
        )],
        Some(TypeExpr::named("T")),
        body,
        Some(pos),
    )
}
