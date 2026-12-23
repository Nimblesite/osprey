//! [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS] A class whose constructor has no
//! function of its own, such as a generic one, gets its fields where it is
//! built. The constructor's arguments and the fields it sets are kept apart: in
//! `G(int w) : w = w + 1, d = w * 2` both initializers read the argument (#858).
use super::ast::{DartClass, DartCtor, DartExpr, DartParam, DartType, ParamFormal};
use super::fresh_cascade::reads_name;
use super::lower::Lowerer;
use super::lower_init::{field_initializer, is_simple_const_init};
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

impl Lowerer<'_> {
    fn class_constructor(&self, owner: &str) -> Option<(DartClass, DartCtor)> {
        let (_, class) = self.project?.classes.get(owner)?;
        Some((class.clone(), class.unnamed_constructor()?.clone()))
    }

    /// The argument `value` for the parameter `param` of `owner`'s constructor,
    /// at the type of what it goes to: the field it fills, else the parameter.
    pub(super) fn lower_ctor_arg(&mut self, owner: &str, param: &str, value: &DartExpr) -> Expr {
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
    pub(super) fn initialize_fields(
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
        self.computed_field(class, ctor, (field, value), given, pos)
    }

    /// `value`, read where only the constructor's parameters and the
    /// class's own statics are in scope.
    fn computed_field(
        &mut self,
        class: &DartClass,
        ctor: &DartCtor,
        (field, value): (&str, &DartExpr),
        given: &[FieldAssignment],
        pos: Position,
    ) -> Expr {
        let read: Vec<&DartParam> = ctor
            .params
            .iter()
            .filter(|param| reads_name(value, &param.name))
            .collect();
        let Some(bindings) = self.bind_arguments(&read, given, pos) else {
            return self.unlowered("a computed field initializer on this class", pos);
        };
        let resolved = super::hierarchy::resolve_ctor_params(&ctor.params, &class.fields);
        let (locals, cells) = (
            std::mem::take(&mut self.bindings),
            std::mem::take(&mut self.local_cells),
        );
        let index = self.project;
        let owner = index.and_then(|index| index.classes.get(&class.name));
        let scope = std::mem::replace(&mut self.class_scope, owner.map(|(_, class)| class));
        drop(self.install_parameter_types(&resolved));
        let value = self.lower_typed_value(value, field_type(class, field));
        self.class_scope = scope;
        (self.bindings, self.local_cells) = (locals, cells);
        super::lower_expr::finish_block(bindings, Some(value), pos)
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
            held.push(super::lower_forms::let_stmt(
                &holder,
                value.clone(),
                Some(at),
            ));
            let at = self.next_synth_pos(pos);
            let holder = Expr::Identifier(holder);
            bound.push(super::lower_forms::let_stmt(&param.name, holder, Some(at)));
        }
        held.append(&mut bound);
        Some(held)
    }
}
