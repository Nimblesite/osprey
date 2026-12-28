//! Values whose type is known only in part ([TYPE-ANY-REIFIED]). A type
//! argument nothing fixed (`Some { value: None }` is an `Opt<Opt<_>>`) has
//! no value of its own in the value, so the value is of every type that
//! fills the hole. It is erased under the spelling of its type with the
//! holes left open, and an arm tests for each such spelling its type fills.

use super::reified::{prototype, spelled, whole_key, MAP_LABEL};
use super::DescKey;
use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use osprey_types::{has_type_var, names, open_spellings, Type, MOST_SPELLINGS};

/// How a hole is spelled in a descriptor's key.
pub(super) const HOLE: &str = "_";

/// Whether `ty` is partly known in a way the open descriptor of its family does
/// not say: a type argument is unknown below its top level, or one argument of a
/// union or a `Result` is known and another is not (`Pick<string, _>`,
/// `Result<_, int>`).
pub(super) fn is_partial(cg: &Codegen, ty: &Type) -> bool {
    let Type::Con { name, args } = ty else {
        return false;
    };
    let known = |arg: &Type| !matches!(arg, Type::Var(_));
    let buried = args.iter().any(|arg| known(arg) && has_type_var(arg));
    let sided = || args.iter().any(known) && !args.iter().all(known);
    let two_sided = || name == names::RESULT || cg.union_variants(name).is_some();
    buried || (sided() && two_sided())
}

/// The descriptor of a value of the partly known type `ty`.
pub(super) fn key(cg: &mut Codegen, ty: &Type) -> Option<DescKey> {
    let Type::Con { name, .. } = ty else {
        return None;
    };
    let open = spelled(ty, Some(HOLE))?;
    // No value fills a hole, so any type stands in for it when the value is
    // restored or rendered.
    let filled = fill(ty);
    match name.as_str() {
        names::LIST | names::RESULT => {
            let proto = prototype(cg, &filled);
            Some(whole_key(cg, open, proto))
        }
        names::MAP => Some(DescKey::Labelled(MAP_LABEL, open)),
        union if cg.union_variants(union).is_some() => {
            drop(cg.anys.union_types.insert(open.clone(), filled));
            Some(DescKey::Union(name.clone(), Some(open)))
        }
        _ => None,
    }
}

/// The descriptors of the partly known types the complete type `ty` fills.
pub(crate) fn filled_by(cg: &mut Codegen, ty: &Type) -> Result<Vec<DescKey>> {
    // A hole stands for a type argument, never for a field a record declares.
    let ty = cg.prog.nominal_type(ty.clone());
    if open_spellings(&ty) > MOST_SPELLINGS {
        return Err(CodegenError::invalid(format!(
            "the arm type `{ty}` has too many type arguments to test"
        )));
    }
    let open = openings(&ty);
    let mut keys = Vec::new();
    for ty in open {
        let ty = cg.prog.canonical_type(ty);
        if is_partial(cg, &ty) {
            keys.extend(key(cg, &ty));
        }
    }
    Ok(keys)
}

/// `ty` with every hole filled.
fn fill(ty: &Type) -> Type {
    osprey_types::map_type_vars(ty, &mut |_| Type::con(names::INT, Vec::new()))
}

/// `ty` with a type of its own for each type argument that no call gave one: no
/// value has that type, so an arm of `Opt<T>` called with a bare `None` selects
/// the values that leave the argument open, and no `Opt<int>`. It is spelled
/// like the hole it stands for, so both have one descriptor.
pub(crate) fn unfilled(ty: &Type) -> Type {
    osprey_types::map_type_vars(ty, &mut |_| Type::con(HOLE, Vec::new()))
}

/// Whether `ty` is the type no value has.
pub(crate) fn is_unfilled(ty: &Type) -> bool {
    ty.is_named(HOLE)
}

/// `ty` as the type its values are read at: any type stands in for one that no
/// value has.
pub(super) fn readable(ty: &Type) -> Type {
    match ty {
        ty if is_unfilled(ty) => Type::con(names::INT, Vec::new()),
        Type::Con { name, args } => Type::con(name.clone(), args.iter().map(readable).collect()),
        Type::Fun { params, ret } => Type::Fun {
            params: params.iter().map(readable).collect(),
            ret: Box::new(readable(ret)),
        },
        other => other.clone(),
    }
}

/// Every type that `ty` fills: `ty` itself and each way of opening its type
/// arguments.
fn openings(ty: &Type) -> Vec<Type> {
    let Type::Con { name, args } = ty else {
        return vec![ty.clone()];
    };
    let mut rows = vec![Vec::new()];
    for arg in args {
        let mut choices = vec![Type::Var(0)];
        choices.extend(openings(arg));
        rows = product(&rows, &choices);
    }
    let applied = |args: Vec<Type>| Type::con(name.clone(), args);
    rows.into_iter().map(applied).collect()
}

/// Each row extended by each choice.
fn product(rows: &[Vec<Type>], choices: &[Type]) -> Vec<Vec<Type>> {
    let extended = |row: &Vec<Type>| {
        let with = |choice: &Type| row.iter().cloned().chain([choice.clone()]).collect();
        choices.iter().map(with).collect::<Vec<Vec<Type>>>()
    };
    rows.iter().flat_map(extended).collect()
}
