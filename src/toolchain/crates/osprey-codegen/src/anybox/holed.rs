//! Values whose type is known only in part ([TYPE-ANY-REIFIED]). A type
//! argument nothing fixed (`Some { value: None }` is an `Opt<Opt<_>>`) has
//! no value of its own in the value, so the value is of every type that
//! fills the hole. It is erased under the spelling of its type with the
//! holes left open, and an arm tests for each such spelling its type fills.

use super::reified::{prototype, spelled, whole_key, MAP_LABEL};
use super::DescKey;
use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use osprey_types::{has_type_var, names, Type};

/// How a hole is spelled in a descriptor's key.
const HOLE: &str = "_";
/// The most open spellings one arm tests for.
const MOST_SPELLINGS: usize = 1024;

/// Whether a type argument of `ty` is unknown below its top level.
pub(super) fn is_buried(ty: &Type) -> bool {
    let buried = |arg: &Type| !matches!(arg, Type::Var(_)) && has_type_var(arg);
    matches!(ty, Type::Con { args, .. } if args.iter().any(buried))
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
        names::LIST => {
            let proto = prototype(cg, &filled);
            Some(whole_key(cg, open, proto))
        }
        names::MAP => Some(DescKey::Labelled(MAP_LABEL, open)),
        union if cg.union_variants(union).is_some() => {
            let _ = cg.anys.union_types.insert(open.clone(), filled);
            Some(DescKey::Union(name.clone(), Some(open)))
        }
        _ => None,
    }
}

/// The descriptors of the partly known types the complete type `ty` fills.
pub(crate) fn filled_by(cg: &mut Codegen, ty: &Type) -> Result<Vec<DescKey>> {
    let open = openings(ty)?;
    let buried = open.iter().filter(|ty| is_buried(ty));
    Ok(buried.filter_map(|ty| key(cg, ty)).collect())
}

/// `ty` with every hole filled.
fn fill(ty: &Type) -> Type {
    let all = |types: &[Type]| types.iter().map(fill).collect();
    match ty {
        Type::Var(_) => Type::con(names::INT, Vec::new()),
        Type::Con { name, args } => Type::con(name.clone(), all(args)),
        other => other.clone(),
    }
}

/// Every type that `ty` fills: `ty` itself and each way of opening its type
/// arguments.
fn openings(ty: &Type) -> Result<Vec<Type>> {
    let Type::Con { name, args } = ty else {
        return Ok(vec![ty.clone()]);
    };
    let mut rows = vec![Vec::new()];
    for arg in args {
        let mut choices = vec![Type::Var(0)];
        choices.extend(openings(arg)?);
        rows = product(&rows, &choices);
        if rows.len() > MOST_SPELLINGS {
            return Err(CodegenError::invalid(format!(
                "the arm type `{ty}` has too many type arguments to test"
            )));
        }
    }
    let applied = |args: Vec<Type>| Type::con(name.clone(), args);
    Ok(rows.into_iter().map(applied).collect())
}

/// Each row extended by each choice.
fn product(rows: &[Vec<Type>], choices: &[Type]) -> Vec<Vec<Type>> {
    let extended = |row: &Vec<Type>| {
        let with = |choice: &Type| row.iter().cloned().chain([choice.clone()]).collect();
        choices.iter().map(with).collect::<Vec<Vec<Type>>>()
    };
    rows.iter().flat_map(extended).collect()
}
