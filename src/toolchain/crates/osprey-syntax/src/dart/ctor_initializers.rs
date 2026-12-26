//! [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS] A class whose constructor has no
//! function of its own, such as a generic one, gets its fields where it is
//! built. The constructor's arguments and the fields it sets are kept apart: in
//! `G(int w) : w = w + 1, d = w * 2` both initializers read the argument (#858).
use super::ast::{DartArg, DartClass, DartCtor, DartExpr, DartParam, DartType, ParamFormal};
use super::fresh_cascade::{first_read, reads_name};
use super::lower::{CtorSig, Lowerer};
use super::lower_init::{field_initializer, is_simple_const_init};
use super::super_values::Constructed;
use osprey_ast::{Expr, FieldAssignment, Position, Stmt};

fn field_type<'a>(class: &'a DartClass, name: &str) -> Option<&'a DartType> {
    let mut fields = class.fields.iter().filter(|field| !field.is_static);
    fields.find(|field| field.name == name)?.ty.as_ref()
}

/// The initializers of `ctor` that read the parameter `name`.
fn readers<'a>(ctor: &'a DartCtor, name: &str) -> Vec<(&'a str, &'a DartExpr)> {
    ctor.initializers
        .iter()
        .filter_map(field_initializer)
        .filter(|(_, value)| reads_name(value, name))
        .collect()
}

/// The field a plain parameter only fills, as `x` does in `: _x = x`.
fn only_fills<'a>(ctor: &'a DartCtor, name: &str) -> Option<&'a str> {
    match readers(ctor, name).as_slice() {
        [(field, DartExpr::Ident(_))] => Some(field),
        _ => None,
    }
}

fn is_plain(ctor: &DartCtor, name: &str) -> bool {
    let mut params = ctor.params.iter();
    params.any(|param| param.name == name && param.formal == ParamFormal::Plain)
}

/// Whether the argument for `name` is no field itself: a plain parameter an
/// initializer reads, or one hidden by the field of its name being set.
fn is_only_read(ctor: &DartCtor, name: &str) -> bool {
    let mut set = ctor.initializers.iter().filter_map(field_initializer);
    is_plain(ctor, name) && (!readers(ctor, name).is_empty() || set.any(|(field, _)| field == name))
}

/// The parameters in `params` that `value` reads.
pub(super) fn parameters_read<'p>(params: &'p [DartParam], value: &DartExpr) -> Vec<&'p DartParam> {
    let read = |param: &&DartParam| reads_name(value, &param.name);
    params.iter().filter(read).collect()
}

impl Lowerer<'_> {
    fn class_constructor(&self, owner: &str) -> Option<(DartClass, DartCtor)> {
        let (_, class) = self.project?.classes.get(owner)?;
        Some((class.clone(), class.unnamed_constructor()?.clone()))
    }

    /// The fields a call to `owner`'s constructor sets where it builds the
    /// record, after the statements that run its arguments.
    pub(super) fn constructor_fields(
        &mut self,
        owner: &str,
        (type_args, args): (&[DartType], &[DartArg]),
        ctor: &CtorSig,
        pos: Position,
    ) -> Constructed {
        let index = self.project;
        let class = index.and_then(|index| Some((index, &index.classes.get(owner)?.1)));
        let runs = |(index, class): (&super::hierarchy::ProjectIndex, &DartClass)| {
            index.declares_functions(class) || index.super_constructor_computes(class, None)
        };
        if let Some((_, class)) = class.filter(|class| runs(*class))
            && let Some(mut built) = self.computed_fields(owner, type_args, args, pos)
        {
            let nullable = |ty: &DartType| matches!(ty, DartType::Nullable(_));
            let unset = class.fields.iter().filter(|field| !field.is_static);
            for field in unset.filter(|field| field.ty.as_ref().is_some_and(nullable)) {
                built.set(&field.name, super::nullable::null_expr());
            }
            return built;
        }
        let mut fields: Vec<FieldAssignment> = Vec::new();
        let mut at = 0;
        for arg in args {
            let param = super::lower_forms::arg_key(arg, &ctor.positional, &mut at);
            fields.push(FieldAssignment {
                value: self.lower_ctor_arg(owner, &param, &arg.value),
                name: param,
            });
        }
        for (param, default) in &ctor.defaults {
            if !fields.iter().any(|given| given.name == *param) {
                fields.push(FieldAssignment {
                    value: self.lower_ctor_arg(owner, param, default),
                    name: param.clone(),
                });
            }
        }
        let ran = self.initialize_fields(owner, &mut fields, pos);
        Constructed { ran, fields }
    }

    /// The argument `value` for the parameter `param` of `owner`'s constructor,
    /// at the type of what it goes to: the field it fills, else the parameter.
    fn lower_ctor_arg(&mut self, owner: &str, param: &str, value: &DartExpr) -> Expr {
        let Some((_, ctor)) = self.class_constructor(owner) else {
            return self.lower_direct_field_arg(owner, param, value);
        };
        if !is_only_read(&ctor, param) {
            return self.lower_direct_field_arg(owner, param, value);
        }
        if let Some(field) = only_fills(&ctor, param) {
            return self.lower_direct_field_arg(owner, field, value);
        }
        let expected = ctor
            .params
            .iter()
            .find(|entry| entry.name == param)
            .and_then(|entry| entry.ty.as_ref());
        self.lower_constructor_arg(value, expected)
    }

    /// Turn the constructor's arguments in `fields`, each under its parameter's
    /// name, into the fields of `owner`. The statements returned run every
    /// argument once, before an initializer reads it.
    fn initialize_fields(
        &mut self,
        owner: &str,
        fields: &mut Vec<FieldAssignment>,
        pos: Position,
    ) -> Vec<Stmt> {
        let mut ran = Vec::new();
        let Some((class, ctor)) = self.class_constructor(owner) else {
            return ran;
        };
        let set: Vec<(&str, &DartExpr)> = ctor
            .initializers
            .iter()
            .filter_map(field_initializer)
            .collect();
        if set.is_empty() {
            return ran;
        }
        for given in fields.iter_mut() {
            let value = std::mem::replace(&mut given.value, Expr::Bool(false));
            given.value = self.capture_if_effectful(value, pos, &mut ran);
        }
        let given = std::mem::take(fields);
        let kept = given
            .iter()
            .filter(|entry| !is_only_read(&ctor, &entry.name));
        fields.extend(kept.cloned());
        for (field, value) in set {
            let value = self.initializer_value(&class, &ctor, (field, value), &given, pos);
            fields.push(FieldAssignment {
                name: field.to_owned(),
                value,
            });
        }
        ran
    }

    fn initializer_value(
        &mut self,
        class: &DartClass,
        ctor: &DartCtor,
        (field, value): (&str, &DartExpr),
        given: &[FieldAssignment],
        pos: Position,
    ) -> Expr {
        if is_simple_const_init(value) {
            return self.lower_direct_field_arg(&class.name, field, value);
        }
        if let DartExpr::Ident(param) = value
            && is_plain(ctor, param)
            && only_fills(ctor, param).is_some()
            && let Some(entry) = given.iter().find(|entry| entry.name == *param)
        {
            return entry.value.clone();
        }
        let params = super::hierarchy::resolve_ctor_params(&ctor.params, &class.fields);
        let expected = field_type(class, field);
        self.constructor_value(&class.name, &params, (value, expected), given, pos)
    }

    /// `value`, as a value of type `expected`, read where only the constructor's
    /// `params` and the statics of its class `owner` are in scope.
    pub(super) fn constructor_value(
        &mut self,
        owner: &str,
        params: &[DartParam],
        (value, expected): (&DartExpr, Option<&DartType>),
        given: &[FieldAssignment],
        pos: Position,
    ) -> Expr {
        let read = parameters_read(params, value);
        let Some(bindings) = self.bind_arguments(&read, given, pos) else {
            return self.unlowered("a computed field initializer on this class", pos);
        };
        if let Some(name) = self.caller_name_read(owner, params, value) {
            let problem = format!(
                "a constructor of `{owner}` reads `{name}`, but where it is called `{name}` is something else. Rename the `{name}` here"
            );
            return self.refuse(&problem, pos);
        }
        let index = self.project;
        let class = index.and_then(|index| index.classes.get(owner));
        let value = self.with_class_scope(class.map(|(_, class)| class), |this| {
            this.value_in_scope(params, (value, expected))
        });
        super::lower_expr::finish_block(bindings, Some(value), pos)
    }

    /// `value` where `params` are the only locals.
    pub(super) fn value_in_scope(
        &mut self,
        params: &[DartParam],
        (value, expected): (&DartExpr, Option<&DartType>),
    ) -> Expr {
        let locals = std::mem::take(&mut self.bindings);
        let cells = std::mem::take(&mut self.local_cells);
        let fields = std::mem::take(&mut self.current_fields);
        drop(self.install_parameter_types(params));
        let value = self.lower_constructor_arg(value, expected);
        (self.bindings, self.local_cells) = (locals, cells);
        self.current_fields = fields;
        value
    }

    /// A local or field of the caller with the name of something else `value`
    /// reads. A static of `owner` carries the class in its own name.
    fn caller_name_read(
        &self,
        owner: &str,
        params: &[DartParam],
        value: &DartExpr,
    ) -> Option<String> {
        let class = self.project.and_then(|index| index.classes.get(owner));
        let fields = class.map_or(&[][..], |(_, class)| class.fields.as_slice());
        let is_own = |name: &str| {
            params.iter().any(|param| param.name == name)
                || fields
                    .iter()
                    .any(|field| field.is_static && field.name == name)
        };
        let caller = self.bindings.keys().chain(&self.current_fields);
        let names = caller.map(String::as_str).filter(|name| !is_own(name));
        first_read(value, names).map(str::to_owned)
    }

    /// Bind each parameter in `read` to its argument. All are read before any is
    /// bound: a caller's local may have the name of another parameter.
    fn bind_arguments(
        &mut self,
        read: &[&DartParam],
        given: &[FieldAssignment],
        pos: Position,
    ) -> Option<Vec<Stmt>> {
        let mut held = Vec::new();
        let mut bound = Vec::new();
        for param in read {
            let value = &given.iter().find(|entry| entry.name == param.name)?.value;
            let at = self.next_synth_pos(pos);
            let holder = format!("__dart#given{}", self.synth_seq);
            // A `null` on its own does not say what it is none of.
            let ty = param
                .ty
                .as_ref()
                .filter(|_| super::nullable::is_null(value));
            held.push(Stmt::Let {
                name: holder.clone(),
                mutable: false,
                ty: ty.map(|ty| super::synthetic_type(self.lower_type(ty))),
                value: value.clone(),
                doc: None,
                position: Some(at),
            });
            let at = self.next_synth_pos(pos);
            let holder = Expr::Identifier(holder);
            bound.push(super::lower_forms::let_stmt(&param.name, holder, Some(at)));
        }
        held.append(&mut bound);
        Some(held)
    }
}
