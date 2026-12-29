//! What the variables and fields of a Dart project may hold
//! ([FLAVOR-DART-LAZY-READS]), by the types they are declared with.
use super::ast::{DartDecl, DartExpr, DartFile, DartType};
use super::collection_ops::Kind;
use super::hierarchy::ProjectIndex;
use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeSet<String>;

/// The variables and fields that may hold a collection, which changes in place.
pub(super) fn collections(files: &[&DartFile]) -> Names {
    let may_hold = |ty: Option<&DartType>| {
        let name = ty.and_then(name_of);
        let any = ["dynamic", "Object", "Iterable"];
        name.is_none_or(|name| any.contains(&name.as_str())) || ty.and_then(Kind::of).is_some()
    };
    let decls = files.iter().flat_map(|file| &file.decls);
    let held = decls
        .flat_map(variables)
        .filter(|(_, ty, _)| may_hold(ty.as_ref()));
    held.map(|(name, ..)| name.clone()).collect()
}

pub(super) fn functions_kept(files: &[&DartFile], index: &ProjectIndex) -> Names {
    let decls = files.iter().flat_map(|file| &file.decls);
    let is_function = |ty: &Option<DartType>| match ty.as_ref().map(DartType::non_nullable) {
        Some(DartType::Function { .. }) => true,
        Some(DartType::Named { name, .. }) => index.typedefs.contains_key(name),
        _ => false,
    };
    let held = decls.flat_map(variables);
    let held = held.filter(|(_, ty, _)| is_function(ty));
    held.map(|(name, ..)| name.clone()).collect()
}

/// A variable or field: its name, its type and what it starts as.
pub(super) type Variable<'f> = (&'f String, &'f Option<DartType>, &'f Option<DartExpr>);

pub(super) fn variables(decl: &DartDecl) -> Vec<Variable<'_>> {
    match decl {
        DartDecl::Var(var) => vec![(&var.name, &var.ty, &var.init)],
        DartDecl::Class(class) => {
            let fields = class.fields.iter();
            fields
                .map(|field| (&field.name, &field.ty, &field.init))
                .collect()
        }
        _ => Vec::new(),
    }
}

pub(super) fn name_of(ty: &DartType) -> Option<String> {
    match ty.non_nullable() {
        DartType::Named { name, .. } => Some(name.clone()),
        _ => None,
    }
}

/// `names`, and all that the `code` of each uses.
pub(super) fn reached(code: &BTreeMap<String, Names>, names: Names) -> Names {
    let mut left: Vec<String> = names.iter().cloned().collect();
    let mut found = names;
    while let Some(name) = left.pop() {
        for used in code.get(&name).into_iter().flatten() {
            if found.insert(used.clone()) {
                left.push(used.clone());
            }
        }
    }
    found
}
