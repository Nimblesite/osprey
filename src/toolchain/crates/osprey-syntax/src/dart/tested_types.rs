//! The Osprey types that answer `value is T` for an erased value
//! ([FLAVOR-DART-RUNTIME-TYPE], [TYPE-ANY-REIFIED]).
//!
//! A type arm tests for one exact type, but Dart's collections are covariant: a
//! `List<int>` is a `List<num>`. So a test for a collection of a type that has
//! subtypes is one arm for each type a value of it can be held at. Where the
//! frontend cannot name all of them, the test is refused: answering for every
//! list said that a `List<String>` is a `List<num>`.

use super::ast::DartType;
use super::lower::Lowerer;
use super::lower_erased_test::{is_erased, scalar_name};
use osprey_ast::TypeExpr;

/// The arms of a type test.
pub(super) struct Tested {
    /// The Osprey types a value of the tested type can be held at.
    pub(super) arms: Vec<TypeExpr>,
    /// Whether one arm proves the whole type, so the tested local can be read
    /// at it. A family arm proves no type argument.
    pub(super) exact: bool,
}

impl Tested {
    fn exactly(ty: TypeExpr) -> Self {
        Self {
            arms: vec![ty],
            exact: true,
        }
    }

    fn family(name: &str) -> Self {
        Self {
            arms: vec![TypeExpr::named(name)],
            exact: false,
        }
    }
}

impl Lowerer<'_> {
    /// The arms `is ty` tests an erased value with. A bare `List` is a list of any
    /// element, which is the list family ([TYPE-ANY-FAMILY]). `None` is a test the
    /// value does not hold the answer to: a set is held as a list, a map does not
    /// say its key type, and a list of `num` holds `double`s.
    pub(super) fn tested_type(&self, ty: &DartType) -> Option<Tested> {
        if let Some(scalar) = scalar_name(ty) {
            return Some(Tested::exactly(TypeExpr::named(scalar)));
        }
        let DartType::Named { name, args, .. } = ty else {
            return None;
        };
        if args.is_empty() && self.type_scope.contains(name) {
            return Some(Tested::exactly(TypeExpr::named(name.clone())));
        }
        match (name.as_str(), args.as_slice()) {
            ("Function", []) => Some(Tested::family("Function")),
            ("List" | "Iterable", []) => Some(Tested::family("List")),
            // A `List<int?>` is no `List<Object>`, and its family does not say so.
            ("List" | "Iterable" | "Map", [.., item]) if is_non_null_top(item) => None,
            ("List" | "Iterable", [element]) if is_top(element) => Some(Tested::family("List")),
            ("Map", []) => Some(Tested::family("Map")),
            ("Map", [key, value]) if is_top(key) && is_top(value) && !is_non_null_top(key) => {
                Some(Tested::family("Map"))
            }
            ("num", []) | ("List" | "Iterable", [_]) => {
                let held = self.held_types(ty)?;
                let arms: Vec<_> = held.iter().map(|ty| self.lower_type(ty)).collect();
                let exact = arms.len() == 1;
                Some(Tested { arms, exact })
            }
            _ => None,
        }
    }

    /// The types a value of the static type `ty` or of a subtype of it is held at,
    /// or `None` when they cannot all be named.
    fn held_types(&self, ty: &DartType) -> Option<Vec<DartType>> {
        let (name, args, pos) = match ty {
            DartType::Nullable(inner) => {
                let held = self.held_types(inner)?;
                let nullable = held.iter().cloned().map(Box::new).map(DartType::Nullable);
                return Some(nullable.chain(held.iter().cloned()).collect());
            }
            DartType::Named { name, args, pos } => (name, args, *pos),
            DartType::Function { .. } => return None,
        };
        let named = |name: &str, args: Vec<DartType>| DartType::Named {
            name: name.to_owned(),
            args,
            pos,
        };
        match (name.as_str(), args.as_slice()) {
            ("num", []) => Some(vec![named("int", vec![]), named("double", vec![])]),
            // A `List<num>` holds `double`s too, and is no `List<double>`.
            ("List" | "Iterable", [element]) if is_double(element) => None,
            ("List" | "Iterable", [element]) => {
                let held = self.held_types(element)?;
                Some(held.into_iter().map(|ty| named("List", vec![ty])).collect())
            }
            _ if scalar_name(ty).is_some() || self.held_whole(name, args) => Some(vec![ty.clone()]),
            _ => None,
        }
    }

    /// Whether every value of the class `name` is held at that class: it has no
    /// subtype, or it is the root its whole family is held at.
    fn held_whole(&self, name: &str, args: &[DartType]) -> bool {
        let Some(project) = self.project.filter(|_| args.is_empty()) else {
            return false;
        };
        let Some((_, class)) = project.classes.get(name) else {
            return false;
        };
        if let Some(root) = project.vtable_family(name) {
            return root == name && class.type_params.is_empty();
        }
        let extended = project
            .classes
            .values()
            .any(|(_, other)| declared_above(other).any(|above| above == name));
        class.type_params.is_empty()
            && !class.is_abstract
            && !extended
            && declared_above(class).next().is_none()
    }
}

/// The classes that `class` extends, mixes in or implements.
fn declared_above(class: &super::ast::DartClass) -> impl Iterator<Item = &str> {
    let supers = class.superclass.iter().chain(&class.mixins);
    supers.chain(&class.interfaces).filter_map(class_name)
}

fn class_name(ty: &DartType) -> Option<&str> {
    match ty {
        DartType::Named { name, .. } => Some(name),
        _ => None,
    }
}

/// `Object`, which takes every type but the nullable ones.
fn is_non_null_top(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { name, args, .. } if name == "Object" && args.is_empty())
}

fn is_double(ty: &DartType) -> bool {
    scalar_name(ty.non_nullable()) == Some("float")
}

/// `Object`, `dynamic` and their nullable forms, which every type is a subtype of.
fn is_top(ty: &DartType) -> bool {
    is_erased(ty.non_nullable())
}

/// `ty` as Dart writes it, for a message.
pub(super) fn as_written(ty: &DartType) -> String {
    let listed = |types: &[DartType]| {
        let types: Vec<_> = types.iter().map(as_written).collect();
        types.join(", ")
    };
    match ty {
        DartType::Named { name, args, .. } if args.is_empty() => name.clone(),
        DartType::Named { name, args, .. } => format!("{name}<{}>", listed(args)),
        DartType::Function { params, ret, .. } => {
            format!("{} Function({})", as_written(ret), listed(params))
        }
        DartType::Nullable(inner) => format!("{}?", as_written(inner)),
    }
}
