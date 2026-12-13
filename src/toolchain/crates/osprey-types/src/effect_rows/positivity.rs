//! A record whose own type occurs to the left of an arrow in one of its fields
//! can hand a stored function itself: `type Fix = { u: fn(Fix) -> int ![] }`
//! with `fn run(f) = f.u(f)` never returns, though every row says it is pure.
//! The type may come back through other declared types, or through `any`,
//! which can hold any of them. A call through such a row-declared field
//! carries `div`, and so does a call whose function type mentions any other
//! non-positive type ([EFFECTS-DIV-POSITIVITY]; Coquand and Paulin,
//! *Inductively defined types*, COLOG-88; Mendler, APAL 51, 1991). A generic
//! head stands for its declaration at its arguments, so `Nest<Knot>` with
//! `step: fn(X) -> int` takes a `Knot`. Kernel-checked in
//! `src/toolchain/benchmarks/proof/error-model/Positivity.lean`.
use crate::ty::Type;
use osprey_ast::{TypeExpr, TypeParam, TypeVariant};
use std::collections::{BTreeSet, HashMap};

/// The erased type: it can hold a value of every declared type.
const ANY: &str = "any";

/// Every declared type's written field and alias types, so a parameter type
/// can be followed back to the record that holds the function.
#[derive(Default)]
pub(super) struct Positivity {
    /// Each declared type to the types its fields or alias write.
    written: HashMap<String, Vec<Type>>,
    /// Each declared type's type parameter names, in order.
    parameters: HashMap<String, Vec<String>>,
    /// Each constructor's declared type (`Roll` belongs to `Fix`).
    owners: HashMap<String, String>,
}

impl Positivity {
    pub(super) fn collect(
        &mut self,
        name: &str,
        parameters: &[TypeParam],
        variants: &[TypeVariant],
        alias: Option<&TypeExpr>,
    ) {
        let written = alias
            .map(|alias| crate::convert::type_expr_to_type(alias, &HashMap::new()))
            .into_iter()
            .chain(
                variants
                    .iter()
                    .flat_map(|variant| variant.fields.iter().map(|field| field_type(&field.ty))),
            );
        self.written
            .entry(name.to_owned())
            .or_default()
            .extend(written);
        let names = parameters.iter().map(|parameter| parameter.name.clone());
        drop(self.parameters.insert(name.to_owned(), names.collect()));
        for variant in variants {
            drop(self.owners.insert(variant.name.clone(), name.to_owned()));
        }
    }

    /// Whether a call through the field typed `ty` on `constructor` can knot:
    /// it takes, left of an arrow, a type leading back to the constructor's
    /// own type or to `any`, or its type names a non-positive type directly
    /// (a positive `Bag` holding a `Knot` is not one). A type parameter stands
    /// for its argument at this instance (`bindings`).
    pub(super) fn negative(
        &self,
        constructor: &str,
        ty: &str,
        bindings: &HashMap<&str, &str>,
    ) -> bool {
        let field = field_type(ty);
        let mut taken = BTreeSet::new();
        self.taken(&field, &mut taken, &mut BTreeSet::new());
        let mut mentioned = BTreeSet::new();
        names_in(&field, &mut mentioned);
        let reached = self.closure(bound(taken, bindings));
        reached.contains(self.owner(constructor))
            || reached.contains(ANY)
            || bound(mentioned, bindings)
                .iter()
                .any(|name| self.non_positive(name))
    }

    /// Whether `name` occurs left of an arrow in a field of a type in its own
    /// strongly connected component: `Knot = { step: fn(Knot) -> int }` is
    /// non-positive, so handing a `Knot` to any stored function can knot it.
    fn non_positive(&self, name: &str) -> bool {
        self.closure(BTreeSet::from([name.to_owned()]))
            .iter()
            .any(|member| self.closure(self.declared_taken(member)).contains(name))
    }

    /// The type names left of an arrow in the fields `name` declares.
    fn declared_taken(&self, name: &str) -> BTreeSet<String> {
        let mut taken = BTreeSet::new();
        for ty in self.written.get(name).into_iter().flatten() {
            self.taken(ty, &mut taken, &mut BTreeSet::new());
        }
        taken
    }

    /// Every type name in a parameter position of a function type inside
    /// `ty`, including those a generic head takes at its arguments.
    fn taken(&self, ty: &Type, taken: &mut BTreeSet<String>, visiting: &mut BTreeSet<String>) {
        if let Type::Fun { params, ret } = ty {
            for param in params {
                names_in(param, taken);
            }
            return self.taken(ret, taken, visiting);
        }
        if let Type::Con { name, args } = ty {
            self.instantiated(name, args, taken, visiting);
        }
        for part in parts(ty).1 {
            self.taken(part, taken, visiting);
        }
    }

    /// The arguments of `name<args>` that its declaration takes left of an
    /// arrow: `Nest<X> = { step: fn(X) -> int }` takes its `X`.
    fn instantiated(
        &self,
        name: &str,
        args: &[Type],
        taken: &mut BTreeSet<String>,
        visiting: &mut BTreeSet<String>,
    ) {
        let Some(parameters) = self.parameters.get(name).filter(|names| !names.is_empty()) else {
            return;
        };
        if !visiting.insert(name.to_owned()) {
            return;
        }
        let mut inner = BTreeSet::new();
        for ty in self.written.get(name).into_iter().flatten() {
            self.taken(ty, &mut inner, visiting);
        }
        let _ = visiting.remove(name);
        for (parameter, argument) in parameters.iter().zip(args) {
            if inner.contains(parameter) {
                names_in(argument, taken);
            }
        }
    }

    /// The declared type `name` stands for: a declared type is itself, even
    /// when another union reuses its name as a variant (`Other = Spare | Knot`).
    fn owner<'s>(&'s self, name: &'s str) -> &'s str {
        if self.written.contains_key(name) {
            return name;
        }
        self.owners.get(name).map_or(name, String::as_str)
    }

    /// Every type reachable from `start` through declared fields and aliases.
    fn closure(&self, start: BTreeSet<String>) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut pending: Vec<String> = start.into_iter().collect();
        while let Some(name) = pending.pop() {
            let name = self.owner(&name).to_owned();
            if !seen.contains(&name) {
                for ty in self.written.get(&name).into_iter().flatten() {
                    let mut next = BTreeSet::new();
                    names_in(ty, &mut next);
                    pending.extend(next);
                }
            }
            let _ = seen.insert(name);
        }
        seen
    }
}

/// `names` with each type parameter replaced by the names its argument at
/// this instance writes.
fn bound(names: BTreeSet<String>, bindings: &HashMap<&str, &str>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for name in names {
        match bindings.get(name.as_str()) {
            Some(argument) => names_in(&field_type(argument), &mut out),
            None => drop(out.insert(name)),
        }
    }
    out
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
