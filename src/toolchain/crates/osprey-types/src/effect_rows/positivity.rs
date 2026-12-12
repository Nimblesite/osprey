//! A record whose own type occurs to the left of an arrow in one of its fields
//! can hand a stored function itself: `type Fix = { u: fn(Fix) -> int ![] }`
//! with `fn run(f) = f.u(f)` never returns, though every row says it is pure.
//! The type may come back through other declared types, or through `any`,
//! which can hold any of them. A call through such a row-declared field
//! carries `div`, and so does a call that takes any other non-positive
//! type ([EFFECTS-DIV-POSITIVITY]; Coquand and Paulin, *Inductively
//! defined types*, COLOG-88; Mendler, APAL 51, 1991). Kernel-checked in
//! `docs/research/error-model-evidence/Positivity.lean`.
use crate::ty::Type;
use osprey_ast::{TypeExpr, TypeVariant};
use std::collections::{BTreeSet, HashMap};

/// The erased type: it can hold a value of every declared type.
const ANY: &str = "any";

/// Which declared types mention which, so a parameter type can be followed
/// back to the record that holds the function.
#[derive(Default)]
pub(super) struct Positivity {
    /// Each declared type to every type name its fields or alias mention.
    mentions: HashMap<String, BTreeSet<String>>,
    /// Each constructor's declared type (`Roll` belongs to `Fix`).
    owners: HashMap<String, String>,
    /// Each declared type to the type names left of an arrow in its fields.
    taken: HashMap<String, BTreeSet<String>>,
}

impl Positivity {
    pub(super) fn collect(
        &mut self,
        name: &str,
        variants: &[TypeVariant],
        alias: Option<&TypeExpr>,
    ) {
        let mentioned = self.mentions.entry(name.to_owned()).or_default();
        let taken = self.taken.entry(name.to_owned()).or_default();
        let written = alias
            .map(|alias| crate::convert::type_expr_to_type(alias, &HashMap::new()))
            .into_iter()
            .chain(
                variants
                    .iter()
                    .flat_map(|variant| variant.fields.iter().map(|field| field_type(&field.ty))),
            );
        for ty in written {
            names_in(&ty, mentioned);
            arrow_parameters(&ty, taken);
        }
        for variant in variants {
            drop(self.owners.insert(variant.name.clone(), name.to_owned()));
        }
    }

    /// Whether the field typed `ty` on `constructor` takes, left of an arrow,
    /// a type that leads back to the constructor's own type or to `any`. A
    /// type parameter there stands for its argument at this instance, so
    /// `Holder<Knot>` with `hold: fn(X) -> int` takes a `Knot`.
    pub(super) fn negative(
        &self,
        constructor: &str,
        ty: &str,
        bindings: &HashMap<&str, &str>,
    ) -> bool {
        let mut written = BTreeSet::new();
        arrow_parameters(&field_type(ty), &mut written);
        let mut taken = BTreeSet::new();
        for name in written {
            match bindings.get(name.as_str()) {
                Some(argument) => names_in(&field_type(argument), &mut taken),
                None => drop(taken.insert(name)),
            }
        }
        let reached = self.closure(taken);
        reached.contains(self.owner(constructor))
            || reached.contains(ANY)
            || reached.iter().any(|name| self.non_positive(name))
    }

    /// Whether `name` occurs left of an arrow in a field of a type in its own
    /// strongly connected component: `Knot = { step: fn(Knot) -> int }` is
    /// non-positive, so handing a `Knot` to any stored function can knot it.
    fn non_positive(&self, name: &str) -> bool {
        self.closure(BTreeSet::from([name.to_owned()]))
            .iter()
            .filter_map(|member| self.taken.get(member))
            .any(|taken| self.closure(taken.clone()).contains(name))
    }

    fn owner<'s>(&'s self, name: &'s str) -> &'s str {
        self.owners.get(name).map_or(name, String::as_str)
    }

    /// Every type reachable from `start` through declared fields and aliases.
    fn closure(&self, start: BTreeSet<String>) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut pending: Vec<String> = start.into_iter().collect();
        while let Some(name) = pending.pop() {
            let name = self.owner(&name).to_owned();
            if let Some(next) = self.mentions.get(&name).filter(|_| !seen.contains(&name)) {
                pending.extend(next.iter().cloned());
            }
            let _ = seen.insert(name);
        }
        seen
    }
}

fn field_type(ty: &str) -> Type {
    crate::convert::type_name_to_type(ty, &HashMap::new())
}

/// The types written directly inside `ty`, and the name it carries, if any.
fn parts(ty: &Type) -> (Option<&String>, Vec<&Type>) {
    match ty {
        Type::Var(_) => (None, Vec::new()),
        Type::Con { name, args } => (Some(name), args.iter().collect()),
        Type::Fun { params, ret } => (None, params.iter().chain([ret.as_ref()]).collect()),
        Type::Record { name, fields } => (Some(name), fields.values().collect()),
        Type::Union { name, variants } => (Some(name), variants.iter().collect()),
    }
}

/// Every type name `ty` mentions, at any position.
fn names_in(ty: &Type, named: &mut BTreeSet<String>) {
    let (name, inner) = parts(ty);
    if let Some(name) = name {
        let _ = named.insert(name.clone());
    }
    for part in inner {
        names_in(part, named);
    }
}

/// Every type name in a parameter position of a function type inside `ty`.
fn arrow_parameters(ty: &Type, taken: &mut BTreeSet<String>) {
    if let Type::Fun { params, ret } = ty {
        for param in params {
            names_in(param, taken);
        }
        return arrow_parameters(ret, taken);
    }
    for part in parts(ty).1 {
        arrow_parameters(part, taken);
    }
}
