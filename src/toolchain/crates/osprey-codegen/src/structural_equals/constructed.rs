//! The type of an operand the checker published no type for. A constructor
//! expression (`Box { v: 1 }`) carries none of its own, yet the checker
//! accepted the comparison, so codegen must not reject it: the constructor's
//! declared fields are instantiated from the types of the expressions written
//! into them. Implements [BUILTIN-STRUCTURAL-EQUALS].

use crate::builder::Codegen;
use osprey_ast::{Expr, FieldAssignment, TypeExpr};
use osprey_types::{names, CtorLayout, Type};
use std::collections::BTreeMap;

/// The concrete type `expr` has before it is generated, or `None` when
/// nothing short of generating it can tell.
pub(crate) fn operand_type(cg: &Codegen, expr: &Expr) -> Option<Type> {
    let ty = match expr {
        Expr::TypeConstructor {
            name,
            type_args,
            fields,
        } => constructed_type(cg, name, type_args, fields),
        // A local's published type, else a payload-free constructor (`Open`),
        // whose type is its owner.
        Expr::Identifier(name) => cg
            .lookup(name)
            .and_then(|value| value.inferred_type)
            .or_else(|| constructed_type(cg, name, &[], &[])),
        // A map literal's keys are strings; its values fix the rest (#551).
        Expr::Map(entries) => entries
            .iter()
            .find_map(|entry| operand_type(cg, &entry.value))
            .map(|value| {
                Type::con(
                    names::MAP,
                    vec![Type::con(names::STRING, Vec::new()), value],
                )
            }),
        other => crate::expr::static_type(cg, other),
    }?;
    (!osprey_types::has_type_var(&ty)).then_some(ty)
}

/// A constructor's owner type with every type parameter bound by a field. A
/// declared generic field is `Var(i)` for the owner's `i`-th parameter
/// (`ProgramTypes::field_type` substitutes the same way), so matching each
/// declared field against its written expression's type binds the parameters.
/// A parameter no field mentions (`None` of `Option<T>`) leaves it open.
fn constructed_type(
    cg: &Codegen,
    name: &str,
    type_args: &[TypeExpr],
    fields: &[FieldAssignment],
) -> Option<Type> {
    let layout = cg.prog.ctors.get(name)?;
    let written = |field: &str| written_type(cg, fields, field);
    complete_type(layout, bound(cg, layout, type_args, written))
}

/// The owner type of constructor `name` when `written` gives the type of the
/// value stored in each field. A type parameter that no value names stays open, as
/// `T` does in `None` and `A` in the `R { b: 1 }` of `L { a: A } | R { b: B }`. There is
/// no type when a field holds a value of an open parameter's type that nothing is
/// known of.
pub(crate) fn built_type(
    cg: &Codegen,
    name: &str,
    written: impl Fn(&str) -> Option<Type>,
) -> Option<Type> {
    let layout = cg.prog.ctors.get(name)?;
    let args = bound(cg, layout, &[], &written);
    let unknown = layout
        .fields
        .iter()
        .any(|(field, ty)| osprey_types::has_type_var(ty) && written(field).is_none());
    if unknown {
        return complete_type(layout, args);
    }
    Some(Type::con(layout.owner.clone(), opened(args)))
}

/// Each parameter's type, a type variable where nothing says what it is.
fn opened(args: Vec<Option<Type>>) -> Vec<Type> {
    let args = (0..).zip(args);
    args.map(|(parameter, ty)| ty.unwrap_or(Type::Var(parameter)))
        .collect()
}

/// The owner type of `layout` at `args`, once every parameter is bound.
fn complete_type(layout: &CtorLayout, args: Vec<Option<Type>>) -> Option<Type> {
    let args: Option<Vec<Type>> = args.into_iter().collect();
    Some(Type::con(layout.owner.clone(), args?))
}

/// Whether a value may be given to a slot of this type in another shape: boxed
/// for an `any` in it, or as the bare payload of a `Result`
/// ([TYPE-ANY], [TYPE-GENERICS-NO-WRAP]).
fn converts(ty: &Type) -> bool {
    crate::aggregate::erasure::contains_any(ty) || ty.is_named(names::RESULT)
}

/// What each type parameter of `layout` stands for in one construction: a type
/// a value is converted to, written as its type argument, else what the types of the values
/// written into the fields say.
fn bound(
    cg: &Codegen,
    layout: &CtorLayout,
    type_args: &[TypeExpr],
    written: impl Fn(&str) -> Option<Type>,
) -> Vec<Option<Type>> {
    let argument = |index| {
        let ty = cg.prog.annotation_type(type_args.get(index)?);
        (converts(&ty) && !osprey_types::has_type_var(&ty)).then_some(ty)
    };
    let mut args: Vec<_> = (0..layout.type_params.len()).map(argument).collect();
    for (field, declared) in &layout.fields {
        if let Some(actual) = written(field) {
            osprey_types::match_type(declared, &actual, &mut |id, ty| bind_var(id, ty, &mut args));
        }
    }
    args
}

fn is_any(ty: &Type) -> bool {
    matches!(ty, Type::Con { name, .. } if name == names::ANY)
}

/// The type of each field of constructor `name` whose value a construction
/// converts: its declared type mentions a type parameter that is `any` or a
/// `Result` here, either written so (`Box<any> { … }`) or fixed by the type of
/// another field's value. The checker lets an `any` field take a value of any
/// type, and a function that returns one ([TYPE-ANY]), and a field written as a
/// `Result` take its bare payload ([TYPE-GENERICS-NO-WRAP]).
pub(crate) fn converted_fields(
    cg: &Codegen,
    name: &str,
    type_args: &[TypeExpr],
    written: &[(String, Option<Type>)],
) -> BTreeMap<String, Type> {
    let Some(layout) = cg.prog.ctors.get(name) else {
        return BTreeMap::new();
    };
    let known = |field: &str| {
        let slot = written.iter().find(|(name, _)| name == field);
        slot.and_then(|(_, ty)| ty.clone())
    };
    let args = opened(bound(cg, layout, type_args, known));
    let settled = |(field, declared): &(String, Type)| {
        let filled = crate::types::substituted(declared, &args);
        let changed = osprey_types::has_type_var(declared)
            && !osprey_types::has_type_var(&filled)
            && converts(&filled);
        changed.then(|| (field.clone(), filled))
    };
    layout.fields.iter().filter_map(settled).collect()
}

fn written_type(cg: &Codegen, fields: &[FieldAssignment], field: &str) -> Option<Type> {
    let written = fields.iter().find(|assignment| assignment.name == field)?;
    operand_type(cg, &written.value)
}

/// Bind parameter `id` to `actual`. The first binding wins and a later one only
/// fills what the earlier field's value left open, unless it is `any`: the checker
/// accepted every field, and only an `any` parameter takes values of two types
/// ([TYPE-ANY]).
fn bind_var(id: u32, actual: &Type, args: &mut [Option<Type>]) {
    let slot = usize::try_from(id)
        .ok()
        .and_then(|index| args.get_mut(index));
    if let Some(slot) = slot {
        *slot = Some(match slot.take() {
            Some(known) if !is_any(actual) => crate::llty::filled(&known, actual),
            _ => actual.clone(),
        });
    }
}
