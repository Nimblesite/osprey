//! One exported function of an inferred `hm` module rendered as an ML
//! signature item ([TYPES-DISCIPLINE-PROTOCOL]), with its type variables
//! numbered in order of appearance so a signature never depends on the
//! solver's counters.

use osprey_ast::Stmt;
use osprey_types::Type;
use std::collections::{BTreeMap, HashMap};

/// One `    name : type` line for an exported function, from the inferred
/// types; `None` for an export that is not a function (a type or a value),
/// which the first version of the seam leaves out of the signature. A function
/// whose type holds an anonymous structural record has no ML spelling, so it is
/// left out too, as `Err("function name")` for the omitted list.
pub(super) fn item(
    assembled: &crate::AssembledProject,
    types: &osprey_types::ProgramTypes,
    namespace: &str,
    module: &str,
    name: &str,
) -> Option<Result<String, String>> {
    if !assembled
        .public_api
        .contains_key(&format!("{namespace}::{module}::{name}"))
    {
        return None;
    }
    let mangled = osprey_ast::symbol::mangle([namespace, module, name]);
    let (params, ret) = types.functions.get(&mangled)?;
    let ctx = Scope {
        assembled,
        namespace,
        module,
    };
    Some(render_item(name, params, ret, &ctx))
}

fn render_item(name: &str, params: &[Type], ret: &Type, ctx: &Scope<'_>) -> Result<String, String> {
    let (mut params, mut ret) = (params.to_vec(), ret.clone());
    let count = renumber(&mut params, &mut ret);
    let rendered = params
        .iter()
        .map(|t| render_type(t, ctx))
        .collect::<Option<Vec<_>>>();
    let (Some(rendered_params), Some(rendered_ret)) = (rendered, render_type(&ret, ctx)) else {
        return Err(format!("function {name}"));
    };
    let taken = format_params(&rendered_params);
    Ok(format!(
        "    {name}{} : {taken} -> {rendered_ret}\n",
        type_binders(count)
    ))
}

fn format_params(params: &[String]) -> String {
    if params.is_empty() {
        String::from("Unit")
    } else {
        format!("({})", params.join(", "))
    }
}

struct Scope<'a> {
    assembled: &'a crate::AssembledProject,
    namespace: &'a str,
    module: &'a str,
}

fn render_type(ty: &Type, scope: &Scope<'_>) -> Option<String> {
    match ty {
        Type::Var(id) => Some(format!("t{id}")),
        Type::Con { name, args } => render_con(name, args, scope),
        Type::Fun { params, ret } => render_fun(params, ret, scope),
        Type::Record { name, fields } => render_record(name, fields, scope),
        Type::Union { name, .. } => Some(unmangle(name, scope)),
    }
}

fn render_con(name: &str, args: &[Type], scope: &Scope<'_>) -> Option<String> {
    let label = unmangle(name, scope);
    if args.is_empty() {
        return Some(label);
    }
    let parts = args
        .iter()
        .map(|arg| render_type(arg, scope))
        .collect::<Option<Vec<_>>>()?;
    Some(format!("{label}<{}>", parts.join(", ")))
}

fn render_fun(params: &[Type], ret: &Type, scope: &Scope<'_>) -> Option<String> {
    let rendered = params
        .iter()
        .map(|param| render_type(param, scope))
        .collect::<Option<Vec<_>>>()?;
    let ret = render_type(ret, scope)?;
    Some(format!("({}) -> {ret}", rendered.join(", ")))
}

/// Named monomorphic (or generic with recoverable type arguments) records
/// spell their declared type name; anonymous structural records have no ML
/// signature spelling and return `None`.
fn render_record(name: &str, fields: &BTreeMap<String, Type>, scope: &Scope<'_>) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let label = unmangle(name, scope);
    let Some((params, decl_fields)) = record_decl(scope.assembled, name) else {
        return Some(label);
    };
    if params.is_empty() {
        return Some(label);
    }
    let args = recover_args(params, decl_fields, fields, scope)?;
    Some(format!("{label}<{}>", args.join(", ")))
}

fn record_decl<'a>(
    assembled: &'a crate::AssembledProject,
    mangled: &str,
) -> Option<(&'a [osprey_ast::TypeParam], &'a [osprey_ast::TypeField])> {
    assembled
        .program
        .statements
        .iter()
        .find_map(|stmt| match_record_decl(stmt, mangled))
}

fn match_record_decl<'a>(
    stmt: &'a Stmt,
    mangled: &str,
) -> Option<(&'a [osprey_ast::TypeParam], &'a [osprey_ast::TypeField])> {
    let Stmt::Type {
        name,
        type_params,
        variants,
        ..
    } = stmt
    else {
        return None;
    };
    let fields = variants.first().map_or(&[][..], |v| v.fields.as_slice());
    (name == mangled).then_some((type_params.as_slice(), fields))
}

fn recover_args(
    params: &[osprey_ast::TypeParam],
    decl_fields: &[osprey_ast::TypeField],
    actual: &BTreeMap<String, Type>,
    scope: &Scope<'_>,
) -> Option<Vec<String>> {
    let mut rendered = Vec::with_capacity(params.len());
    for param in params {
        let found = decl_fields
            .iter()
            .find(|field| field.ty.trim() == param.name)
            .and_then(|field| actual.get(&field.name))?;
        rendered.push(render_type(found, scope)?);
    }
    Some(rendered)
}

fn unmangle(name: &str, scope: &Scope<'_>) -> String {
    let Some(source) = scope.assembled.source_name_by_mangled.get(name) else {
        return name.to_string();
    };
    let in_module = format!("{}::{}::", scope.namespace, scope.module);
    if let Some(rest) = source.strip_prefix(&in_module) {
        return rest.to_string();
    }
    let in_namespace = format!("{}::", scope.namespace);
    if let Some(rest) = source.strip_prefix(&in_namespace) {
        return rest.to_string();
    }
    source.clone()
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
fn renumber(params: &mut [Type], ret: &mut Type) -> usize {
    let mut names: HashMap<osprey_types::VarId, osprey_types::VarId> = HashMap::new();
    for ty in params.iter_mut().chain(std::iter::once(ret)) {
        rename_vars(ty, &mut names);
    }
    names.len()
}

fn rename_vars(ty: &mut Type, names: &mut HashMap<osprey_types::VarId, osprey_types::VarId>) {
    match ty {
        Type::Var(id) => {
            let next = u32::try_from(names.len()).unwrap_or(u32::MAX);
            *id = *names.entry(*id).or_insert(next);
        }
        Type::Con { args, .. } => rename_all(args.iter_mut(), names),
        Type::Fun { params, ret } => {
            rename_all(params.iter_mut(), names);
            rename_vars(ret, names);
        }
        Type::Record { fields, .. } => rename_all(fields.values_mut(), names),
        Type::Union { .. } => {}
    }
}

fn rename_all<'a>(
    items: impl IntoIterator<Item = &'a mut Type>,
    names: &mut HashMap<osprey_types::VarId, osprey_types::VarId>,
) {
    for item in items {
        rename_vars(item, names);
    }
}
