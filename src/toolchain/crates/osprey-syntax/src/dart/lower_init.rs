//! [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS] Evaluate field initializers in their declaring library.
use super::ast::{DartArg, DartClass, DartCtor, DartExpr};
use super::hierarchy::ProjectIndex;
use super::lower::Lowerer;
use osprey_ast::{Expr, FieldAssignment, Parameter, Stmt, TypeExpr};
use std::collections::BTreeMap;

impl ProjectIndex {
    pub(super) fn initialized_constructor(&self, name: &str) -> Option<&DartCtor> {
        let (_, class) = self.classes.get(name)?;
        let ctor = class.unnamed_constructor()?;
        if class.is_abstract
            || class.is_sealed
            || self.mutable_classes.contains(name)
            || super::state::state_base(class).is_some()
            || !class.type_params.is_empty()
            || !class.mixins.is_empty()
            || ctor.is_factory
            || ctor.initializers.is_empty()
            || (ctor.body.is_some() && !super::ctor_bodies::runs_on_record(self, class, ctor))
            || ctor.redirect.is_some()
            || direct_constructor(class, ctor)
            || ctor
                .params
                .iter()
                .any(|p| p.is_optional && constructor_default(class, p, &DartExpr::Null).is_none())
        {
            return None;
        }
        if class.superclass.is_some() && !self.noop_parent_construction(name) {
            return None;
        }
        ctor.initializers
            .iter()
            .all(|initializer| field_initializer(initializer).is_some())
            .then_some(ctor)
    }

    fn noop_parent_construction(&self, name: &str) -> bool {
        let dispatched =
            self.vtable_root_of(name).is_some() && self.subclass_ctors.contains_key(name);
        if !dispatched && !self.sealed_parents.contains_key(name) {
            return false;
        }
        self.instantiated_ancestors(name).into_iter()
            .filter(|(ancestor, _)| ancestor.name != name)
            .all(|(ancestor, _)| {
                ancestor.mixins.is_empty()
                    && ancestor.superclass.as_ref().is_none_or(|base| matches!(
                        base, super::ast::DartType::Named { name, .. } if self.classes.contains_key(name)
                    ))
                    && ancestor.fields.iter().all(|field| field.is_static)
                    && (ancestor.constructors.is_empty() || ancestor.constructors.iter().any(|ctor| {
                        !ctor.is_factory && ctor.named.is_none() && ctor.params.is_empty() && ctor.initializers.is_empty()
                            && ctor.body.is_none() && ctor.redirect.is_none()
                    }))
            })
    }
}

impl Lowerer<'_> {
    pub(super) fn lower_initialized_call(
        &mut self,
        name: &str,
        args: &[DartArg],
        pos: osprey_ast::Position,
    ) -> Option<Expr> {
        let index = self.project?;
        let (_, class) = index.classes.get(name)?;
        if let Some(ctor) = class.unnamed_constructor()
            && !index.mutable_classes.contains(name)
            && !ctor.initializers.is_empty()
            && builds_record_at_call(index, class, ctor)
        {
            return self.lower_direct_ctor_call(name, class, ctor, args, pos);
        }
        let ctor = index.initialized_constructor(name)?;
        let absent = DartExpr::Null;
        let Some(bound) = bind_constructor_arguments(class, ctor, args, &absent) else {
            return Some(
                self.unlowered("arguments for a constructor with field initializers", pos),
            );
        };
        let (bindings, arguments) = self.order_initialized_args(class, ctor, bound, pos);
        let call = Expr::Call {
            function: Box::new(Expr::Identifier(initializer_name(name))),
            arguments,
            named_arguments: Vec::new(),
        };
        let call = self.run_constructor_body(name, None, call);
        Some(super::lower_expr::finish_block(bindings, Some(call), pos))
    }

    fn order_initialized_args(
        &mut self,
        class: &DartClass,
        ctor: &DartCtor,
        bound: Vec<(&str, &DartExpr)>,
        pos: osprey_ast::Position,
    ) -> (Vec<Stmt>, Vec<Expr>) {
        let mut bindings = Vec::new();
        let mut by_name: BTreeMap<&str, Expr> = BTreeMap::new();
        for (param_name, expr) in bound {
            let expected = ctor
                .params
                .iter()
                .find(|p| p.name == param_name)
                .and_then(|p| constructor_parameter_type(class, p));
            let lowered = self.lower_constructor_arg(expr, expected);
            let value = self.capture_if_effectful(lowered, pos, &mut bindings);
            drop(by_name.insert(param_name, value));
        }
        let arguments = ctor
            .params
            .iter()
            .filter_map(|p| by_name.remove(p.name.as_str()))
            .collect();
        (bindings, arguments)
    }

    pub(super) fn lower_initialized_constructor(&mut self, class: &DartClass) -> Option<Stmt> {
        let project = self.project?;
        let ctor = project.initialized_constructor(&class.name)?;
        let resolved = super::hierarchy::resolve_ctor_params(&ctor.params, &class.fields);
        let parameters = resolved
            .iter()
            .map(|param| Parameter {
                name: param.name.clone(),
                ty: param
                    .ty
                    .as_ref()
                    .map(|ty| super::synthetic_type(self.lower_type(ty))),
                inline_constraint: false,
            })
            .collect();
        let previous = self.install_parameter_types(&resolved);
        let body = self.initialized_body(class, ctor);
        self.bindings = previous;
        Some(Stmt::Function {
            name: initializer_name(&class.name),
            type_params: Vec::new(),
            parameters,
            return_type: constructed_type(project, &class.name),
            effects: Vec::new(),
            effect_tail: None,
            effect_row_present: false,
            body,
            doc: None,
            position: Some(ctor.pos),
        })
    }

    fn initialized_body(&mut self, class: &DartClass, ctor: &DartCtor) -> Expr {
        let mut values: BTreeMap<String, Expr> = ctor
            .params
            .iter()
            .filter(|p| p.initializes_field())
            .map(|p| (p.name.clone(), Expr::Identifier(p.name.clone())))
            .collect();
        let mut statements = Vec::new();
        for (index, initializer) in ctor.initializers.iter().enumerate() {
            let Some((name, value)) = field_initializer(initializer) else {
                return self.unlowered("non-field constructor initializers", ctor.pos);
            };
            let Some(field) = class
                .fields
                .iter()
                .find(|field| !field.is_static && field.name == name)
            else {
                return self.unlowered(
                    "a constructor initializer for an undeclared instance field",
                    ctor.pos,
                );
            };
            let binding = format!("__dart.fieldInit{index}");
            if values
                .insert(name.to_owned(), Expr::Identifier(binding.clone()))
                .is_some()
            {
                return self.unlowered("multiple initializers for one instance field", ctor.pos);
            }
            statements.push(Stmt::Let {
                name: binding,
                mutable: false,
                ty: field
                    .ty
                    .as_ref()
                    .map(|ty| super::synthetic_type(self.lower_type(ty))),
                value: self.lower_typed_value(value, field.ty.as_ref()),
                doc: None,
                position: Some(ctor.pos),
            });
        }
        let fields = self.initialized_fields(class, ctor, &mut values);
        let value = self.initialized_allocation(class, fields);
        Expr::Block {
            statements,
            value: Some(Box::new(value)),
            position: Some(ctor.pos),
        }
    }

    fn initialized_fields(
        &mut self,
        class: &DartClass,
        ctor: &DartCtor,
        values: &mut BTreeMap<String, Expr>,
    ) -> Vec<FieldAssignment> {
        class
            .fields
            .iter()
            .filter(|field| !field.is_static)
            .map(|field| {
                let value = values
                    .remove(&field.name)
                    .or_else(|| {
                        field
                            .init
                            .as_ref()
                            .map(|init| self.lower_typed_value(init, field.ty.as_ref()))
                    })
                    .or_else(|| {
                        // Dart initialises a nullable field nobody initialises to `null`.
                        matches!(field.ty, Some(super::ast::DartType::Nullable(_)))
                            .then(|| self.lower_typed_value(&DartExpr::Null, field.ty.as_ref()))
                    })
                    .unwrap_or_else(|| {
                        self.unlowered("a field missing its constructor initializer", ctor.pos)
                    });
                FieldAssignment {
                    name: field.name.clone(),
                    value,
                }
            })
            .collect()
    }

    fn initialized_allocation(
        &mut self,
        class: &DartClass,
        mut fields: Vec<FieldAssignment>,
    ) -> Expr {
        if let Some(ctor) = self
            .project
            .and_then(|index| index.subclass_ctors.get(&class.name))
        {
            return Expr::Call {
                function: Box::new(Expr::Identifier(ctor.fn_name.clone())),
                arguments: fields.into_iter().map(|field| field.value).collect(),
                named_arguments: Vec::new(),
            };
        }
        fields.extend(self.runtime_tag_assignment(&class.name));
        Expr::TypeConstructor {
            name: class.name.clone(),
            type_args: Vec::new(),
            fields,
        }
    }
}

/// The type a constructor of `class` returns: a sealed subclass's is its
/// union's, left to inference when that union takes type arguments.
fn constructed_type(project: &ProjectIndex, class: &str) -> Option<TypeExpr> {
    let Some(parent) = project.sealed_parents.get(class) else {
        return Some(super::synthetic_named(class));
    };
    let (_, union) = project.classes.get(parent)?;
    union
        .type_params
        .is_empty()
        .then(|| super::synthetic_named(parent))
}

pub(super) fn field_initializer(expr: &DartExpr) -> Option<(&str, &DartExpr)> {
    let DartExpr::Assign {
        target,
        op: None,
        value,
        ..
    } = expr
    else {
        return None;
    };
    let name = match target.as_ref() {
        DartExpr::Ident(name) => name,
        DartExpr::Field { target, field } if matches!(target.as_ref(), DartExpr::Ident(name) if name == "this") => {
            field
        }
        _ => return None,
    };
    Some((name, value))
}

pub(super) fn initializer_name(name: &str) -> String {
    format!("{name}.dartInitializer")
}

// [FLAVOR-DART-DIRECT-NAMED-CONSTRUCTORS] A bodyless constructor whose
// formals initialize all stored fields needs only a constructor expression.
impl Lowerer<'_> {
    pub(super) fn lower_direct_named_ctor(
        &mut self,
        owner: &str,
        name: &str,
        args: &[DartArg],
        pos: osprey_ast::Position,
    ) -> Option<Expr> {
        let index = self.project?;
        let (_, class) = index.classes.get(owner)?;
        let ctor = class
            .constructors
            .iter()
            .find(|ctor| ctor.named.as_deref() == Some(name))?;
        if index.mutable_classes.contains(owner) || !builds_record_at_call(index, class, ctor) {
            return None;
        }
        self.lower_direct_ctor_call(owner, class, ctor, args, pos)
    }

    fn lower_direct_ctor_call(
        &mut self,
        owner: &str,
        class: &DartClass,
        ctor: &DartCtor,
        args: &[DartArg],
        pos: osprey_ast::Position,
    ) -> Option<Expr> {
        use std::collections::BTreeSet;

        let absent = DartExpr::Null;
        let bound = bind_constructor_arguments(class, ctor, args, &absent)?;
        let mut seen = BTreeSet::new();
        let mut fields = Vec::new();
        for (field, value) in bound {
            let _ = seen.insert(field);
            fields.push(FieldAssignment {
                name: field.to_owned(),
                value: self.lower_direct_field_arg(owner, field, value),
            });
        }
        let init_map: BTreeMap<&str, &DartExpr> = ctor
            .initializers
            .iter()
            .filter_map(field_initializer)
            .collect();
        for field in class.fields.iter().filter(|f| !f.is_static) {
            if seen.contains(field.name.as_str()) {
                continue;
            }
            let value = init_map
                .get(field.name.as_str())
                .copied()
                .or(field.init.as_ref())
                .unwrap_or(&absent);
            fields.push(FieldAssignment {
                name: field.name.clone(),
                value: self.lower_direct_field_arg(owner, &field.name, value),
            });
        }
        let record = self.ordered_direct_construction(owner, Vec::new(), fields, pos);
        Some(self.run_constructor_body(owner, ctor.named.as_deref(), record))
    }

    pub(super) fn lower_direct_field_arg(
        &mut self,
        owner: &str,
        field: &str,
        value: &DartExpr,
    ) -> Expr {
        let expected = self
            .project
            .and_then(|index| index.classes.get(owner))
            .and_then(|(_, class)| {
                class
                    .fields
                    .iter()
                    .find(|entry| !entry.is_static && entry.name == field)
            })
            .and_then(|entry| entry.ty.as_ref());
        self.lower_constructor_arg(value, expected)
    }

    fn lower_constructor_arg(
        &mut self,
        value: &DartExpr,
        expected: Option<&super::ast::DartType>,
    ) -> Expr {
        if matches!(expected, Some(super::ast::DartType::Named { name, .. }) if name == "double") {
            self.lower_numeric_arg(value, true)
        } else {
            self.lower_typed_value(value, expected)
        }
    }
}

pub(super) fn direct_constructor(class: &DartClass, ctor: &DartCtor) -> bool {
    ctor.body.is_none() && direct_shape(class, ctor)
}

/// Whether a call site builds `ctor`'s record itself: a direct constructor,
/// or one shaped like it whose body then runs on that record (#769).
pub(super) fn builds_record_at_call(
    index: &ProjectIndex,
    class: &DartClass,
    ctor: &DartCtor,
) -> bool {
    direct_shape(class, ctor)
        && (ctor.body.is_none() || super::ctor_bodies::runs_on_record(index, class, ctor))
}

fn direct_shape(class: &DartClass, ctor: &DartCtor) -> bool {
    use super::ast::ParamFormal;
    use std::collections::BTreeSet;

    if class.is_abstract
        || class.is_sealed
        || class.superclass.is_some()
        || !class.mixins.is_empty()
        || !class.type_params.is_empty()
        || ctor.is_factory
        || ctor.redirect.is_some()
        || ctor.params.iter().any(|param| {
            param.formal != ParamFormal::This
                || (param.is_optional
                    && constructor_default(class, param, &DartExpr::Null).is_none())
        })
    {
        return false;
    }
    let mut inits = BTreeMap::new();
    for init in &ctor.initializers {
        let Some((name, expr)) = field_initializer(init) else {
            return false;
        };
        if !is_simple_const_init(expr) {
            return false;
        }
        let _ = inits.insert(name, expr);
    }
    let formals: BTreeSet<_> = ctor
        .params
        .iter()
        .map(|param| param.name.as_str())
        .collect();
    class.fields.iter().filter(|f| !f.is_static).all(|field| {
        let name = field.name.as_str();
        formals.contains(name)
            || inits.contains_key(name)
            || field.init.as_ref().is_some_and(is_simple_const_init)
            || matches!(field.ty, Some(super::ast::DartType::Nullable(_)))
    })
}

pub(super) fn is_simple_const_init(expr: &DartExpr) -> bool {
    match expr {
        DartExpr::Bool(_)
        | DartExpr::Int(_)
        | DartExpr::Float(_)
        | DartExpr::Str(_)
        | DartExpr::Null => true,
        DartExpr::Unary { op, operand } if op == "-" || op == "!" => is_simple_const_init(operand),
        _ => false,
    }
}

fn bind_constructor_arguments<'a>(
    class: &'a DartClass,
    ctor: &'a DartCtor,
    args: &'a [DartArg],
    absent: &'a DartExpr,
) -> Option<Vec<(&'a str, &'a DartExpr)>> {
    use std::collections::BTreeSet;

    let mut positional = ctor.params.iter().filter(|param| !param.is_named);
    let mut seen = BTreeSet::new();
    let mut fields = Vec::with_capacity(ctor.params.len());
    for arg in args {
        let param = if let Some(name) = arg.name.as_deref() {
            ctor.params
                .iter()
                .find(|param| param.is_named && param.argument_label() == name)?
        } else {
            positional.next()?
        };
        if !seen.insert(param.name.as_str()) {
            return None;
        }
        fields.push((param.name.as_str(), &arg.value));
    }
    for param in ctor
        .params
        .iter()
        .filter(|param| !seen.contains(param.name.as_str()))
    {
        let default = constructor_default(class, param, absent)?;
        fields.push((param.name.as_str(), default));
    }
    Some(fields)
}

fn constructor_parameter_type<'a>(
    class: &'a DartClass,
    param: &'a super::ast::DartParam,
) -> Option<&'a super::ast::DartType> {
    param.ty.as_ref().or_else(|| {
        class
            .fields
            .iter()
            .find(|field| param.initializes_field() && !field.is_static && field.name == param.name)
            .and_then(|field| field.ty.as_ref())
    })
}

fn constructor_default<'a>(
    class: &DartClass,
    param: &'a super::ast::DartParam,
    absent: &'a DartExpr,
) -> Option<&'a DartExpr> {
    use super::ast::DartType;

    if !param.is_optional {
        return None;
    }
    match param.default.as_ref() {
        Some(
            value @ (DartExpr::Int(_)
            | DartExpr::Float(_)
            | DartExpr::Bool(_)
            | DartExpr::Str(_)
            | DartExpr::Null),
        ) => Some(value),
        Some(_) => None,
        None => matches!(
            constructor_parameter_type(class, param),
            Some(DartType::Nullable(_))
        )
        .then_some(absent),
    }
}

impl Lowerer<'_> {
    fn capture_if_effectful(
        &mut self,
        value: Expr,
        pos: osprey_ast::Position,
        bindings: &mut Vec<Stmt>,
    ) -> Expr {
        if inline_constructor_field(&value) {
            return value;
        }
        self.synth_seq = self.synth_seq.saturating_add(1);
        let name = format!("__dart#ctorArgument{}", self.synth_seq);
        bindings.push(capture_constructor_argument(
            name.clone(),
            value,
            pos,
            self.synth_seq,
        ));
        Expr::Identifier(name)
    }

    pub(super) fn ordered_direct_construction(
        &mut self,
        name: &str,
        type_args: Vec<TypeExpr>,
        mut fields: Vec<FieldAssignment>,
        pos: osprey_ast::Position,
    ) -> Expr {
        let mut bindings = Vec::new();
        self.capture_fields(&mut fields, pos, &mut bindings);
        fields.extend(self.runtime_tag_assignment(name));
        let value = Expr::TypeConstructor {
            name: name.to_owned(),
            type_args,
            fields,
        };
        super::lower_expr::finish_block(bindings, Some(value), pos)
    }
}

// A class whose constructor has no function of its own, such as a generic one,
// computes `twice = width * 2` where it is built, from the values its fields got.
impl Lowerer<'_> {
    /// Run each argument once, before its field and a computed one read it.
    pub(super) fn capture_fields(
        &mut self,
        fields: &mut [FieldAssignment],
        pos: osprey_ast::Position,
        bindings: &mut Vec<Stmt>,
    ) {
        for field in fields {
            let value = std::mem::replace(&mut field.value, Expr::Bool(false));
            field.value = self.capture_if_effectful(value, pos, bindings);
        }
    }

    pub(super) fn computed_field_initializer(
        &mut self,
        class: &DartClass,
        ctor: &DartCtor,
        field: &str,
        value: &DartExpr,
        built: &[FieldAssignment],
        pos: osprey_ast::Position,
    ) -> Expr {
        let mut bindings = Vec::new();
        for param in ctor
            .params
            .iter()
            .filter(|param| super::fresh_cascade::reads_name(value, &param.name))
        {
            let Some(given) = built.iter().find(|entry| entry.name == param.name) else {
                return self.unlowered("a computed field initializer on this class", pos);
            };
            bindings.push(Stmt::Let {
                name: param.name.clone(),
                mutable: false,
                ty: None,
                value: given.value.clone(),
                doc: None,
                position: Some(self.next_synth_pos(pos)),
            });
        }
        let resolved = super::hierarchy::resolve_ctor_params(&ctor.params, &class.fields);
        let previous = self.install_parameter_types(&resolved);
        let expected = class
            .fields
            .iter()
            .find(|entry| !entry.is_static && entry.name == field)
            .and_then(|entry| entry.ty.as_ref());
        let value = self.lower_typed_value(value, expected);
        self.bindings = previous;
        super::lower_expr::finish_block(bindings, Some(value), pos)
    }
}

fn capture_constructor_argument(
    name: String,
    value: Expr,
    pos: osprey_ast::Position,
    sequence: u32,
) -> Stmt {
    Stmt::Let {
        name,
        mutable: false,
        ty: None,
        value,
        doc: None,
        position: Some(osprey_ast::Position {
            line: pos.line.max(1),
            column: 300_000_u32.saturating_add(sequence),
        }),
    }
}

fn inline_constructor_field(value: &Expr) -> bool {
    match value {
        Expr::Bool(_) | Expr::Integer(_) | Expr::Float(_) | Expr::Str(_) | Expr::Identifier(_) => {
            true
        }
        // The unit value, as in `null` (`Error { message: () }`): a `null`
        // argument stays written out, where a field's row sees it holds no
        // function ([FLAVOR-DART-FIELD-ROWS]).
        Expr::Block {
            statements,
            value: None,
            ..
        } => statements.is_empty(),
        Expr::Object(fields) | Expr::TypeConstructor { fields, .. } => fields
            .iter()
            .all(|field| inline_constructor_field(&field.value)),
        Expr::Unary { operand, .. }
        | Expr::FieldAccess {
            target: operand, ..
        } => inline_constructor_field(operand),
        Expr::Binary { left, right, .. } => {
            inline_constructor_field(left) && inline_constructor_field(right)
        }
        _ => false,
    }
}

impl Lowerer<'_> {
    pub(super) fn lower_double_constant(&self, target: &DartExpr, field: &str) -> Option<Expr> {
        let DartExpr::Ident(name) = target else {
            return None;
        };
        if name != "double"
            || self.bindings.contains_key(name)
            || self.current_fields.contains(name)
        {
            return None;
        }
        match field {
            "infinity" => Some(Expr::Float(f64::INFINITY)),
            "negativeInfinity" => Some(Expr::Float(f64::NEG_INFINITY)),
            _ => None,
        }
    }
}
