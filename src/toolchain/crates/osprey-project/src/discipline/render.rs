//! One exported function of an inferred `hm` module rendered as an ML
//! signature item ([TYPES-DISCIPLINE-PROTOCOL]), with its type variables
//! numbered in order of appearance so a signature never depends on the
//! solver's counters.

use std::collections::HashMap;

/// One `    name : type` line for an exported function, from the inferred
/// types; `None` for an export that is not a function (a type or a value),
/// which the first version of the seam leaves out of the signature. A function
/// whose type holds a structural record has no ML spelling, so it is left out
/// too, as `Err("function name")` for the omitted list.
pub(super) fn item(
    assembled: &crate::AssembledProject,
    types: &osprey_types::ProgramTypes,
    namespace: &str,
    module: &str,
    name: &str,
) -> Option<Result<String, String>> {
    let source_name = format!("{namespace}::{module}::{name}");
    if !assembled.public_api.contains_key(&source_name) {
        return None;
    }
    let mangled = osprey_ast::symbol::mangle([namespace, module, name]);
    let (params, ret) = types.functions.get(&mangled)?;
    let mut params = params.clone();
    let mut ret = ret.clone();
    if params.iter().chain(std::iter::once(&ret)).any(holds_record) {
        return Some(Err(format!("function {name}")));
    }
    let count = renumber(&mut params, &mut ret);
    let binders = type_binders(count);
    let params = params.iter().map(ToString::to_string).collect::<Vec<_>>();
    // ML spells no empty parameter list in a type: a function of nothing
    // takes `Unit`, which a definition `name () = ...` satisfies.
    let taken = if params.is_empty() {
        String::from("Unit")
    } else {
        format!("({})", params.join(", "))
    };
    Some(Ok(format!("    {name}{binders} : {taken} -> {ret}\n")))
}

/// Whether `ty` mentions a structural record, which ML cannot spell.
fn holds_record(ty: &osprey_types::Type) -> bool {
    match ty {
        osprey_types::Type::Record { .. } => true,
        osprey_types::Type::Con { args, .. } => args.iter().any(holds_record),
        osprey_types::Type::Fun { params, ret } => {
            params.iter().any(holds_record) || holds_record(ret)
        }
        osprey_types::Type::Var(_) | osprey_types::Type::Union { .. } => false,
    }
}

/// `<t0, t1>` for the `count` type variables of a polymorphic export, so the
/// line parses as a generic signature value; nothing for a monomorphic one.
fn type_binders(count: usize) -> String {
    if count == 0 {
        return String::new();
    }
    let names = (0..count)
        .map(|index| format!("t{index}"))
        .collect::<Vec<_>>();
    format!("<{}>", names.join(", "))
}

/// Rename the type variables of one export `t0, t1, ...` in order of first
/// appearance, so a signature does not depend on the solver's counters.
fn renumber(params: &mut [osprey_types::Type], ret: &mut osprey_types::Type) -> usize {
    let mut names: HashMap<osprey_types::VarId, osprey_types::VarId> = HashMap::new();
    for ty in params.iter_mut().chain(std::iter::once(ret)) {
        rename_vars(ty, &mut names);
    }
    names.len()
}

fn rename_vars(
    ty: &mut osprey_types::Type,
    names: &mut HashMap<osprey_types::VarId, osprey_types::VarId>,
) {
    match ty {
        osprey_types::Type::Var(id) => {
            let next = u32::try_from(names.len()).unwrap_or(u32::MAX);
            *id = *names.entry(*id).or_insert(next);
        }
        osprey_types::Type::Con { args, .. } => {
            for arg in args.iter_mut() {
                rename_vars(arg, names);
            }
        }
        osprey_types::Type::Fun { params, ret } => {
            for param in params.iter_mut() {
                rename_vars(param, names);
            }
            rename_vars(ret, names);
        }
        // A record never reaches renumbering: `item` leaves its function out.
        osprey_types::Type::Record { .. } | osprey_types::Type::Union { .. } => {}
    }
}
