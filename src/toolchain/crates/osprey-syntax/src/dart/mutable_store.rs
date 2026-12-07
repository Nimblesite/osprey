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
    EffectOperation, Expr, FieldAssignment, HandlerArm, ImportDecl, ImportMember, ImportSelection,
    ImportTarget, MatchArm, NamespaceName, OperationMode, Parameter, Pattern, Position, Stage,
    Stmt, SymbolPath, TypeExpr, TypeField, TypeVariant,
};
use std::collections::{BTreeMap, BTreeSet};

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
                    for method in &class.methods {
                        if method.is_static {
                            continue;
                        }
                        if let Some(body) = &method.body {
                            let visible = unshadowed_fields(&own_fields, method, body);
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
            let visible = unshadowed_fields(&only, method, body);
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
    method: &super::ast::DartFn,
    body: &super::ast::DartFnBody,
) -> BTreeSet<&'a str> {
    let mut locals: BTreeSet<&str> = method.params.iter().map(|p| p.name.as_str()).collect();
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
            if let Some((cls, fields)) = owner
                && fields.contains(name.as_str())
            {
                let _ = mutable_classes.insert(cls.to_owned());
            }
            scan_expr(value, owner, mutable_classes, list_fields, assign_fields);
        }
        DartStmt::MemberAssign { target, value, .. } => {
            if let (Some((cls, fields)), Some(field)) = (owner, indexed_own_field(target))
                && fields.contains(field)
            {
                let _ = mutable_classes.insert(cls.to_owned());
            }
            if let DartExpr::Field {
                target: recv,
                field,
            } = target
            {
                if matches!(recv.as_ref(), DartExpr::Ident(n) if n == "this") {
                    if let Some((cls, fields)) = owner
                        && fields.contains(field.as_str())
                    {
                        let _ = mutable_classes.insert(cls.to_owned());
                    }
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
                    DartExpr::Ident(name) => {
                        if let Some((cls, fields)) = owner
                            && fields.contains(name.as_str())
                        {
                            let _ = mutable_classes.insert(cls.to_owned());
                        }
                    }
                    DartExpr::Field {
                        target: recv,
                        field: f,
                    } => {
                        if matches!(recv.as_ref(), DartExpr::Ident(n) if n == "this") {
                            if let Some((cls, fields)) = owner
                                && fields.contains(f.as_str())
                            {
                                let _ = mutable_classes.insert(cls.to_owned());
                            }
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

pub(super) fn alloc_fn_name(class_name: &str) -> String {
    format!("{class_name}_alloc")
}

pub(super) fn fields_type_name(class_name: &str) -> String {
    format!("{class_name}_Fields")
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

fn perform_op(effect: &str, operation: &str, arguments: Vec<Expr>, pos: Position) -> Expr {
    Expr::Perform {
        effect: effect.to_owned(),
        operation: operation.to_owned(),
        arguments,
        named_arguments: Vec::new(),
        position: Some(pos),
    }
}

pub(super) fn op_decl(name: &str, params: Vec<(&str, &str)>, ret: &str, pos: Position) -> EffectOperation {
    let param_tys: Vec<&str> = params.iter().map(|(_, ty)| *ty).collect();
    let ty = format!("fn({}) -> {ret}", param_tys.join(", "));
    let parameters = params
        .into_iter()
        .map(|(pname, pty)| Parameter {
            name: pname.to_owned(),
            ty: Some(TypeExpr::named(pty)),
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

impl Lowerer<'_> {
    /// The handle and store class of own field `field` when it lives in a
    /// mutable store; `explicit` for `this.field`, which no local shadows.
    pub(super) fn own_mutable_field(&self, field: &str, explicit: bool) -> Option<(Expr, String)> {
        let owner = self.current_mutable.as_ref()?;
        if !self.current_fields.contains(field) || (!explicit && self.bindings.contains_key(field))
        {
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
                doc: None,
                position: Some(class.pos),
            },
            Stmt::Type {
                name: fields_name.clone(),
                type_params: Vec::new(),
                variants: vec![TypeVariant {
                    name: fields_name.clone(),
                    fields: instance_fields
                        .iter()
                        .map(|f| TypeField {
                            name: f.name.clone(),
                            ty: inferred_field_type(f)
                                .as_ref()
                                .map_or_else(|| "any".to_owned(), |t| self.type_string(t)),
                            constraint: None,
                            effects: None,
                        })
                        .collect(),
                }],
                alias: None,
                validation_func: None,
                opaque: false,
                doc: None,
                position: Some(class.pos),
            },
            Stmt::Effect {
                stage: Stage::Dynamic,
                name: eff.clone(),
                type_params: Vec::new(),
                operations: vec![
                    op_decl("alloc", vec![("init", &fields_name)], "int", class.pos),
                    op_decl("read", vec![("id", "int")], &fields_name, class.pos),
                    op_decl(
                        "write",
                        vec![("id", "int"), ("next", &fields_name)],
                        "Unit",
                        class.pos,
                    ),
                ],
                doc: None,
                position: Some(class.pos),
            },
            self.build_alloc_fn(class, &eff, &fields_name, &instance_fields),
            self.build_store_runner(class, &eff, &fields_name),
        ];
        for field in &instance_fields {
            self.emit_field_accessors(class, field, &instance_fields, &eff, &fields_name, &mut out);
        }
        self.lower_static_and_named_members(class, &class.name, &mut out);
        let prev_fields = std::mem::replace(
            &mut self.current_fields,
            instance_fields.iter().map(|f| f.name.clone()).collect(),
        );
        let prev_types = self.install_field_types(&class.fields);
        let prev_mutable = self.current_mutable.replace(MutableOwner {
            class: class.name.clone(),
            cells: None,
        });
        for method in &class.methods {
            if !method.is_static
                && let Some(stmt) = self.lower_instance_method(class, method)
            {
                out.push(stmt);
            }
        }
        self.current_mutable = prev_mutable;
        self.current_fields = prev_fields;
        self.field_types = prev_types;
        out
    }

    fn build_alloc_handle(
        &mut self,
        class: &DartClass,
        eff: &str,
        fields_name: &str,
        instance_fields: &[&DartField],
        ctor: Option<&super::ast::DartCtor>,
    ) -> Expr {
        let param_names: BTreeSet<String> = ctor
            .map(|c| c.params.iter().map(|p| p.name.clone()).collect())
            .unwrap_or_default();
        let init_map: BTreeMap<&str, &DartExpr> = ctor
            .map(|c| {
                c.initializers
                    .iter()
                    .filter_map(super::lower_init::field_initializer)
                    .collect()
            })
            .unwrap_or_default();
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
        Expr::TypeConstructor {
            name: class.name.clone(),
            type_args: Vec::new(),
            fields: vec![FieldAssignment {
                name: HANDLE_FIELD.to_owned(),
                value: id_expr,
            }],
        }
    }

    pub(super) fn lower_mutable_named_ctor_body(
        &mut self,
        class: &DartClass,
        ctor: &super::ast::DartCtor,
    ) -> Expr {
        let eff = store_effect_name(&class.name);
        let fields_name = fields_type_name(&class.name);
        let instance_fields: Vec<&DartField> =
            class.fields.iter().filter(|f| !f.is_static).collect();
        let handle = self.build_alloc_handle(class, &eff, &fields_name, &instance_fields, Some(ctor));
        let Some(body) = &ctor.body else {
            return handle;
        };
        let prev_fields = std::mem::replace(
            &mut self.current_fields,
            instance_fields.iter().map(|f| f.name.clone()).collect(),
        );
        let prev_types = self.install_field_types(&class.fields);
        let prev_mutable = self.current_mutable.replace(MutableOwner {
            class: class.name.clone(),
            cells: None,
        });
        let run = self.lower_fn_body(body, false);
        self.current_mutable = prev_mutable;
        self.current_fields = prev_fields;
        self.field_types = prev_types;
        Expr::Block {
            statements: vec![
                Stmt::Let {
                    name: "this".to_owned(),
                    mutable: false,
                    ty: Some(TypeExpr::named(&class.name)),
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
                        ty: ty.as_ref().map(|t| self.lower_type(t)),
                        inline_constraint: false,
                    }
                })
                .collect()
        });
        let prev_bindings = ctor
            .map(|c| self.install_parameter_types(&c.params))
            .unwrap_or_else(|| self.bindings.clone());
        let body = if let Some(c) = ctor
            && c.is_factory
            && let Some(factory_body) = &c.body
        {
            self.lower_fn_body(factory_body, false)
        } else {
            self.build_alloc_handle(class, eff, fields_name, instance_fields, ctor)
        };
        self.bindings = prev_bindings;
        Stmt::Function {
            name: alloc_fn_name(&class.name),
            type_params: Vec::new(),
            parameters: params,
            return_type: Some(TypeExpr::named(&class.name)),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body,
            doc: None,
            position: Some(class.pos),
        }
    }

    fn build_store_runner(&mut self, class: &DartClass, eff: &str, fields_name: &str) -> Stmt {
        let handler_pos = self.next_synth_pos(class.pos);
        let lambda_pos = self.next_synth_pos(class.pos);
        let alloc_body = Expr::Block {
            statements: vec![
                Stmt::Let {
                    name: "__id".to_owned(),
                    mutable: false,
                    ty: None,
                    value: positional_call(
                        "listLength",
                        vec![Expr::Identifier("__store".to_owned())],
                    ),
                    doc: None,
                    position: Some(class.pos),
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
                    position: Some(class.pos),
                },
            ],
            value: Some(Box::new(Expr::Identifier("__id".to_owned()))),
            position: Some(class.pos),
        };
        let read_body = Expr::Match {
            value: Box::new(positional_call(
                "listGet",
                vec![
                    Expr::Identifier("__store".to_owned()),
                    Expr::Identifier("id".to_owned()),
                ],
            )),
            arms: vec![
                MatchArm {
                    pattern: Pattern::Constructor {
                        name: "Success".to_owned(),
                        fields: vec!["value".to_owned()],
                        sub_patterns: Vec::new(),
                    },
                    body: Expr::Identifier("value".to_owned()),
                },
                MatchArm {
                    pattern: Pattern::Constructor {
                        name: "Error".to_owned(),
                        fields: Vec::new(),
                        sub_patterns: Vec::new(),
                    },
                    body: nullable::raise_error("Invalid mutable object handle"),
                },
            ],
        };
        let list_ty = TypeExpr {
            generic_params: vec![TypeExpr::named(fields_name)],
            ..TypeExpr::named("List")
        };
        let update_lambda = Expr::Lambda {
            parameters: vec![
                Parameter {
                    name: "__acc".to_owned(),
                    ty: Some(list_ty.clone()),
                    inline_constraint: false,
                },
                Parameter {
                    name: "__item".to_owned(),
                    ty: Some(TypeExpr::named(fields_name)),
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
                    position: Some(class.pos),
                }),
                arms: vec![
                    MatchArm {
                        pattern: Pattern::Literal(Box::new(Expr::Bool(true))),
                        body: positional_call(
                            "listAppend",
                            vec![
                                Expr::Identifier("__acc".to_owned()),
                                Expr::Identifier("next".to_owned()),
                            ],
                        ),
                    },
                    MatchArm {
                        pattern: Pattern::Literal(Box::new(Expr::Bool(false))),
                        body: positional_call(
                            "listAppend",
                            vec![
                                Expr::Identifier("__acc".to_owned()),
                                Expr::Identifier("__item".to_owned()),
                            ],
                        ),
                    },
                ],
            }),
            position: Some(lambda_pos),
        };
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
                value: Expr::List(Vec::new(), Some(class.pos)),
                doc: None,
                position: Some(class.pos),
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
        Stmt::Function {
            name: store_runner_name(&class.name),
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
            body,
            doc: None,
            position: Some(class.pos),
        }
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
        let this_id = Expr::FieldAccess {
            target: Box::new(Expr::Identifier("this".to_owned())),
            field: HANDLE_FIELD.to_owned(),
        };
        let get_pos = self.next_synth_pos(field.pos);
        out.push(Stmt::Function {
            name: accessor(&class.name, GET, &field.name),
            type_params: Vec::new(),
            parameters: vec![Parameter {
                name: "this".to_owned(),
                ty: Some(TypeExpr::named(&class.name)),
                inline_constraint: false,
            }],
            return_type: field_ty.as_ref().map(|t| self.lower_type(t)),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body: Expr::FieldAccess {
                target: Box::new(perform_op(eff, "read", vec![this_id.clone()], get_pos)),
                field: field.name.clone(),
            },
            doc: None,
            position: Some(field.pos),
        });
        let set_read_pos = self.next_synth_pos(field.pos);
        let set_write_pos = self.next_synth_pos(field.pos);
        out.push(Self::build_update_fn(
            class,
            accessor(&class.name, SET, &field.name),
            Some(Parameter {
                name: "value".to_owned(),
                ty: field_ty.as_ref().map(|t| self.lower_type(t)),
                inline_constraint: false,
            }),
            &field.name,
            &Expr::Identifier("value".to_owned()),
            all_fields,
            eff,
            fields_name,
            set_read_pos,
            set_write_pos,
            field.pos,
        ));
        if let Some(elem_ty) = field_ty
            .as_ref()
            .and_then(super::stdlib_methods::list_element_of)
        {
            let add_read_pos = self.next_synth_pos(field.pos);
            let add_write_pos = self.next_synth_pos(field.pos);
            let appended = positional_call(
                "listAppend",
                vec![
                    Expr::FieldAccess {
                        target: Box::new(Expr::Identifier("__cur".to_owned())),
                        field: field.name.clone(),
                    },
                    Expr::Identifier("item".to_owned()),
                ],
            );
            out.push(Self::build_update_fn(
                class,
                accessor(&class.name, "dartAdd", &field.name),
                Some(Parameter {
                    name: "item".to_owned(),
                    ty: Some(self.lower_type(elem_ty)),
                    inline_constraint: false,
                }),
                &field.name,
                &appended,
                all_fields,
                eff,
                fields_name,
                add_read_pos,
                add_write_pos,
                field.pos,
            ));
            let clr_read_pos = self.next_synth_pos(field.pos);
            let clr_write_pos = self.next_synth_pos(field.pos);
            out.push(Self::build_update_fn(
                class,
                accessor(&class.name, "dartClear", &field.name),
                None,
                &field.name,
                &Expr::List(Vec::new(), Some(field.pos)),
                all_fields,
                eff,
                fields_name,
                clr_read_pos,
                clr_write_pos,
                field.pos,
            ));
        } else if matches!(
            field_ty.as_ref().map(DartType::non_nullable),
            Some(DartType::Named { name, .. })
                if matches!(name.as_str(), "Map" | "HashMap" | "LinkedHashMap" | "SplayTreeMap")
        ) {
            let clr_read_pos = self.next_synth_pos(field.pos);
            let clr_write_pos = self.next_synth_pos(field.pos);
            out.push(Self::build_update_fn(
                class,
                accessor(&class.name, "dartClear", &field.name),
                None,
                &field.name,
                &Expr::Map(Vec::new()),
                all_fields,
                eff,
                fields_name,
                clr_read_pos,
                clr_write_pos,
                field.pos,
            ));
        }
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
        read_pos: Position,
        write_pos: Position,
        pos: Position,
    ) -> Stmt {
        let this_id = Expr::FieldAccess {
            target: Box::new(Expr::Identifier("this".to_owned())),
            field: HANDLE_FIELD.to_owned(),
        };
        let mut params = vec![Parameter {
            name: "this".to_owned(),
            ty: Some(TypeExpr::named(&class.name)),
            inline_constraint: false,
        }];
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
                    Expr::FieldAccess {
                        target: Box::new(Expr::Identifier("__cur".to_owned())),
                        field: f.name.clone(),
                    }
                },
            })
            .collect();
        let body = Expr::Block {
            statements: vec![
                Stmt::Let {
                    name: "__cur".to_owned(),
                    mutable: false,
                    ty: None,
                    value: perform_op(eff, "read", vec![this_id.clone()], read_pos),
                    doc: None,
                    position: Some(pos),
                },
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
        Stmt::Function {
            name: fn_name,
            type_params: Vec::new(),
            parameters: params,
            return_type: Some(TypeExpr::named("Unit")),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body,
            doc: None,
            position: Some(pos),
        }
    }

    /// Lower a constructor call `C(...)` for a mutable-store class to
    /// `C_alloc(...)`, its arguments in the unnamed constructor's parameter
    /// order (named ones included), with defaults for those left out.
    pub(super) fn lower_mutable_ctor_call(&mut self, name: &str, args: &[DartArg]) -> Option<Expr> {
        if !self.is_mutable_class(name) {
            return None;
        }
        let ctor = self.ctors.get(name)?.clone();
        let mut by_name: BTreeMap<String, Expr> = BTreeMap::new();
        let mut pos_idx = 0;
        for arg in args {
            let key = if let Some(n) = &arg.name {
                n.clone()
            } else if let Some(n) = ctor.positional.get(pos_idx) {
                pos_idx += 1;
                n.clone()
            } else {
                pos_idx += 1;
                format!("_{pos_idx}")
            };
            drop(by_name.insert(key, self.lower_expr(&arg.value)));
        }
        for (def_name, def_expr) in &ctor.defaults {
            if !by_name.contains_key(def_name) {
                drop(by_name.insert(def_name.clone(), self.lower_expr(def_expr)));
            }
        }
        let (_, class) = self.project?.classes.get(name)?;
        let unnamed = class.constructors.iter().find(|c| c.named.is_none());
        let ordered: Vec<Expr> = unnamed
            .into_iter()
            .flat_map(|c| &c.params)
            .filter_map(|p| by_name.remove(&p.name))
            .collect();
        Some(Expr::Call {
            function: Box::new(Expr::Identifier(alloc_fn_name(name))),
            arguments: ordered,
            named_arguments: Vec::new(),
        })
    }

    /// Lower `obj.field` on a mutable-store class instance to `obj.__get_field()`.
    pub(super) fn lower_mutable_field_read(
        &mut self,
        target: &DartExpr,
        field: &str,
    ) -> Option<Expr> {
        let DartType::Named { name, args, .. } = self.expression_type_hint(target)? else {
            return None;
        };
        if !args.is_empty() || !self.is_mutable_class(&name) {
            return None;
        }
        let (_, cls) = self.project?.classes.get(&name)?;
        if !cls.fields.iter().any(|f| !f.is_static && f.name == field) {
            return None;
        }
        let method = accessor(&name, GET, field);
        self.record_mutable_import(&name, &method);
        Some(Expr::MethodCall {
            target: Box::new(self.lower_expr(target)),
            method,
            arguments: Vec::new(),
            named_arguments: Vec::new(),
        })
    }

    pub(super) fn record_mutable_import(&mut self, class_name: &str, member: &str) {
        let Some(ns) = self
            .project
            .and_then(|p| p.class_namespaces.get(class_name))
            .cloned()
        else {
            return;
        };
        if self.library.is_some_and(|l| l.namespace() == ns) {
            return;
        }
        let _ = self.mutable_imports.insert((ns, member.to_owned()));
    }

    /// Lower `obj.listField.add(x)` / `listField.add(x)` / `.clear()` on a mutable-store class.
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
        let (owner_expr, field_name, owner_class, external) = match target {
            DartExpr::Ident(field) => {
                let (owner, cls) = self.own_mutable_field(field, false)?;
                (owner, field.as_str(), cls, false)
            }
            DartExpr::Field {
                target: recv,
                field,
            } => {
                let DartType::Named {
                    name, args: targs, ..
                } = self.expression_type_hint(recv)?
                else {
                    return None;
                };
                if !targs.is_empty() || !self.is_mutable_class(&name) {
                    return None;
                }
                (self.lower_expr(recv), field.as_str(), name, true)
            }
            _ => return None,
        };
        let lowered_args = match args {
            [first, ..] if kind == "dartAdd" => vec![self.lower_expr(&first.value)],
            _ if kind == "dartAdd" => return None,
            _ => Vec::new(),
        };
        let full_method = accessor(&owner_class, kind, field_name);
        if external {
            self.record_mutable_import(&owner_class, &full_method);
        }
        Some(Expr::MethodCall {
            target: Box::new(owner_expr),
            method: full_method,
            arguments: lowered_args,
            named_arguments: Vec::new(),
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
                let DartType::Named { name, args, .. } = self.expression_type_hint(recv)? else {
                    return None;
                };
                if !args.is_empty() || !self.is_mutable_class(&name) {
                    return None;
                }
                let (_, cls) = self.project?.classes.get(&name)?;
                if !cls.fields.iter().any(|f| !f.is_static && f.name == *field) {
                    return None;
                }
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
        self.record_mutable_import(&owner_class, &setter);
        Some(Expr::MethodCall {
            target: Box::new(owner_expr),
            method: setter,
            arguments: vec![self.lower_expr(value)],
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
        self.record_mutable_import(&owner_class, &getter);
        self.record_mutable_import(&owner_class, &setter);
        let recv_name = "__dart#mut_recv";
        let current = Expr::MethodCall {
            target: Box::new(Expr::Identifier(recv_name.to_owned())),
            method: getter,
            arguments: Vec::new(),
            named_arguments: Vec::new(),
        };
        let next = super::lower_forms::apply_compound_op(op, current, self.lower_expr(value), pos);
        let write = Expr::MethodCall {
            target: Box::new(Expr::Identifier(recv_name.to_owned())),
            method: setter,
            arguments: vec![next],
            named_arguments: Vec::new(),
        };
        Some(Expr::Block {
            statements: vec![Stmt::Let {
                name: recv_name.to_owned(),
                mutable: false,
                ty: None,
                value: owner_expr,
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(write)),
            position: Some(pos),
        })
    }

    pub(super) fn next_synth_pos(&mut self, base: Position) -> Position {
        self.synth_seq = self.synth_seq.saturating_add(1);
        Position {
            line: base.line.max(1),
            column: 200_000_u32.saturating_add(self.synth_seq),
        }
    }
}

/// Wrap the Dart entry `main()` in every `C_Store_run` handler needed by
/// mutable-store classes and every `State` scope across all project libraries.
pub(super) fn install_store_handlers(
    outputs: &mut [Parsed],
    sources: &[(&str, Option<DartLibrary<'_>>)],
    index: &ProjectIndex,
) {
    let Some(entry) = find_entry_index(outputs, sources) else {
        return;
    };
    let mut runners: Vec<(Option<String>, String)> = Vec::new();
    for (idx, (_, library)) in sources.iter().enumerate() {
        let Some(output) = outputs.get(idx) else {
            continue;
        };
        for class_name in &index.mutable_classes {
            let runner = store_runner_name(class_name);
            if has_runner_fn(&output.program.statements, &runner) {
                runners.push((library.map(DartLibrary::namespace), runner));
            }
        }
        for (class_name, field_name) in &index.mutable_statics {
            let runner = super::static_cells::static_cell_runner(class_name, field_name);
            if has_runner_fn(&output.program.statements, &runner) {
                runners.push((library.map(DartLibrary::namespace), runner));
            }
        }
        for (_, class) in index.classes.values() {
            let runner = super::state_cells::scope_name(&class.name);
            if super::state::state_base(class).is_some()
                && has_runner_fn(&output.program.statements, &runner)
            {
                runners.push((library.map(DartLibrary::namespace), runner));
            }
        }
    }
    if runners.is_empty() {
        return;
    }
    let entry_lib = sources.get(entry).and_then(|(_, l)| *l);
    if let Some(output) = outputs.get_mut(entry) {
        let imports: Vec<Stmt> = runners
            .iter()
            .filter_map(|(ns, runner)| {
                let ns = ns.as_ref()?;
                Some(Stmt::Import(ImportDecl {
                    target: ImportTarget {
                        namespace: NamespaceName::Identifier(ns.clone()),
                        path: SymbolPath::single("Library".to_owned()),
                    },
                    selection: ImportSelection::Members(vec![ImportMember {
                        name: runner.clone(),
                        alias: None,
                    }]),
                    alias: None,
                    position: None,
                }))
            })
            .collect();
        let runner_names: Vec<String> = runners.into_iter().map(|(_, r)| r).collect();
        wrap_main_with_runners(&mut output.program.statements, entry_lib, &runner_names);
        if !imports.is_empty() {
            drop(output.program.statements.splice(0..0, imports));
        }
    }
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

fn has_runner_fn(statements: &[Stmt], target: &str) -> bool {
    statements.iter().any(|stmt| match stmt {
        Stmt::Function { name, .. } => name == target,
        Stmt::Namespace { body, .. } => has_runner_fn(body, target),
        Stmt::Module { body, .. } => body
            .iter()
            .any(|item| matches!(item.declaration.as_ref(), Stmt::Function { name, .. } if name == target)),
        _ => false,
    })
}

fn wrap_main_with_runners(
    statements: &mut [Stmt],
    entry_lib: Option<DartLibrary<'_>>,
    runners: &[String],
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
    if matches!(expr, Expr::Handler { effect, .. } if effect == "Arith" || effect.contains("DartError"))
        && let Expr::Handler { body, .. } = expr
    {
        return unwrap_entry_handlers(body.as_mut());
    }
    expr
}

fn wrap_main_in_slice(statements: &mut [Stmt], runners: &[String]) {
    for stmt in statements {
        if let Stmt::Function { name, body, .. } = stmt
            && name == "main"
        {
            let target = unwrap_entry_handlers(body);
            for (idx, runner) in runners.iter().rev().enumerate() {
                let inner = target.clone();
                let col = 220_000_u32.saturating_add(u32::try_from(idx).unwrap_or(0));
                *target = Expr::Call {
                    function: Box::new(Expr::Identifier(runner.clone())),
                    arguments: vec![Expr::Lambda {
                        parameters: Vec::new(),
                        return_type: Some(TypeExpr::named("Unit")),
                        body: Box::new(inner),
                        position: Some(Position {
                            line: 1,
                            column: col,
                        }),
                    }],
                    named_arguments: Vec::new(),
                };
            }
            return;
        }
    }
}
