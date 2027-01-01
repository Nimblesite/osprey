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
    Some(format_item(name, params, ret, (namespace, module)))
}

fn format_item(
    name: &str,
    params: &[osprey_types::Type],
    ret: &osprey_types::Type,
    scope: (&str, &str),
) -> Result<String, String> {
    if params.iter().any(holds_anonymous_record) || holds_anonymous_record(ret) {
        return Err(format!("function {name}"));
    }
    let (mut params, mut ret) = (params.to_vec(), ret.clone());
    name_records(&mut params, &mut ret, scope);
    let binders = type_binders(renumber(&mut params, &mut ret));
    let taken = taken_params(&params);
    Ok(format!("    {name}{binders} : {taken} -> {ret}\n"))
}

/// ML spells no empty parameter list in a type: a function of nothing takes `Unit`.
fn taken_params(params: &[osprey_types::Type]) -> String {
    if params.is_empty() {
        return String::from("Unit");
    }
    let parts: Vec<String> = params.iter().map(ToString::to_string).collect();
    format!("({})", parts.join(", "))
}

/// Whether `ty` mentions an anonymous structural record, which ML cannot spell.
/// Named record types (`!name.is_empty()`) have an ML spelling by declared name
/// ([TYPES-DISCIPLINE-SIGNED], #1017).
fn holds_anonymous_record(ty: &osprey_types::Type) -> bool {
    match ty {
        osprey_types::Type::Record { name, .. } => name.is_empty(),
        osprey_types::Type::Con { args, .. } => args.iter().any(holds_anonymous_record),
        osprey_types::Type::Fun { params, ret } => {
            params.iter().any(holds_anonymous_record) || holds_anonymous_record(ret)
        }
        osprey_types::Type::Var(_) | osprey_types::Type::Union { .. } => false,
    }
}

/// Replace each named `Type::Record` with its declared ML type name so `Display`
/// renders `Box` instead of a structural `{ ... }` row.
fn name_records(
    params: &mut [osprey_types::Type],
    ret: &mut osprey_types::Type,
    scope: (&str, &str),
) {
    for ty in params.iter_mut().chain(std::iter::once(ret)) {
        name_record_in(ty, scope);
    }
}

fn name_record_in(ty: &mut osprey_types::Type, scope: (&str, &str)) {
    match ty {
        osprey_types::Type::Record { name, .. } if !name.is_empty() => {
            let name = short_record_name(name, scope.0, scope.1);
            *ty = osprey_types::Type::Con { name, args: vec![] };
        }
        osprey_types::Type::Con { args, .. } => {
            for arg in args {
                name_record_in(arg, scope);
            }
        }
        osprey_types::Type::Fun { params, ret } => {
            for param in params {
                name_record_in(param, scope);
            }
            name_record_in(ret, scope);
        }
        _ => {}
    }
}

fn short_record_name(name: &str, namespace: &str, module: &str) -> String {
    let decoded = osprey_ast::symbol::demangle(name);
    let source = decoded.as_deref().unwrap_or(name);
    let here = format!("{namespace}::{module}::");
    let same_ns = format!("{namespace}::");
    source
        .strip_prefix(&here)
        .or_else(|| source.strip_prefix(&same_ns))
        .unwrap_or(source)
        .to_string()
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
