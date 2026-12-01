//! Nominal runtime identity on Dart vtable instances with closed type arguments.
use super::ast::DartType;
use super::generic_hierarchy::declared_instance;
use super::hierarchy::ProjectIndex;
use osprey_ast::{Expr, FieldAssignment, MatchArm, Pattern, TypeField};

// '#' cannot occur in a Dart identifier.
const TYPE_NAME: &str = "__dart#typeName";

impl ProjectIndex {
    pub(super) fn specialized_receiver_matches(
        &self,
        receiver: &DartType,
        expected: &DartType,
    ) -> Option<bool> {
        let (view, closed) = self.specialized_receiver_view(receiver, expected)?;
        closed
            .then(|| closed_subtype(self, &view, expected))
            .flatten()
    }

    pub(super) fn specialized_receiver_view(
        &self,
        receiver: &DartType,
        expected: &DartType,
    ) -> Option<(DartType, bool)> {
        let DartType::Named {
            name: receiver_name,
            ..
        } = receiver
        else {
            return None;
        };
        let DartType::Named { name: target, .. } = expected else {
            return None;
        };
        // Inherited bodies can mention type parameters from their original declaration.
        let shadowed: Vec<_> = self
            .instantiated_ancestors(receiver_name)
            .into_iter()
            .flat_map(|(class, _)| {
                class
                    .type_params
                    .iter()
                    .chain(class.methods.iter().flat_map(|method| &method.type_params))
            })
            .collect();
        let view = self.instantiated_supertype(receiver, target)?;
        let closed = closed_avoiding(self, &view, &shadowed);
        closed_avoiding(self, expected, &shadowed).then_some((view, closed))
    }

    pub(super) fn nominal_runtime_members(&self, expected: &DartType) -> Option<Vec<String>> {
        let DartType::Named { name, .. } = expected else {
            return None;
        };
        let _ = self.classes.get(name)?;
        if !is_closed(self, expected) {
            return None;
        }
        let mut has_projection = self.has_nominal_runtime_type(name);
        let mut members = Vec::new();
        for (_, class) in self.classes.values().filter(|(_, class)| {
            !class.is_abstract && !class.is_sealed && self.has_nominal_runtime_type(&class.name)
        }) {
            let Some(actual) = self.instantiated_supertype(&declared_instance(class), name) else {
                continue;
            };
            has_projection = true;
            if !is_closed(self, &actual) {
                return None;
            }
            if closed_subtype(self, &actual, expected)? {
                members.push(class.name.clone());
            }
        }
        has_projection.then_some(members)
    }
}

pub(super) fn is_closed(index: &ProjectIndex, ty: &DartType) -> bool {
    closed_avoiding(index, ty, &[])
}

pub(super) fn closed_avoiding(index: &ProjectIndex, ty: &DartType, shadowed: &[&String]) -> bool {
    match ty {
        DartType::Named { name, args, .. } => {
            !shadowed.contains(&name)
                && type_arity(index, name) == Some(args.len())
                && args.iter().all(|arg| closed_avoiding(index, arg, shadowed))
        }
        DartType::Nullable(inner) => closed_avoiding(index, inner, shadowed),
        DartType::Function { .. } => false,
    }
}

fn type_arity(index: &ProjectIndex, name: &str) -> Option<usize> {
    if let Some((_, class)) = index.classes.get(name) {
        return Some(class.type_params.len());
    }
    match name {
        "Object" | "dynamic" | "void" | "Never" | "Null" | "bool" | "int" | "double" | "num"
        | "String" => Some(0),
        "List" | "Set" | "Iterable" | "Future" | "Stream" => Some(1),
        "Map" => Some(2),
        _ => None,
    }
}

pub(super) fn closed_subtype(
    index: &ProjectIndex,
    actual: &DartType,
    expected: &DartType,
) -> Option<bool> {
    if named(actual, "Never") || named(expected, "dynamic") || named(expected, "void") {
        return Some(true);
    }
    if let DartType::Nullable(inner) = expected {
        if named(inner, "Object") || named(actual, "Null") {
            return Some(true);
        }
        return closed_subtype(index, nonnullable(actual), inner);
    }
    let DartType::Named {
        name: actual_name, ..
    } = actual
    else {
        return Some(false);
    };
    let DartType::Named {
        name: expected_name,
        args: expected_args,
        ..
    } = expected
    else {
        return None;
    };
    if expected_name == "Object" {
        return Some(!matches!(actual_name.as_str(), "Null" | "dynamic" | "void"));
    }
    if expected_name == "num" && matches!(actual_name.as_str(), "int" | "double") {
        return Some(true);
    }
    matched_arguments(index, actual, actual_name, expected_name, expected_args)
}

fn matched_arguments(
    index: &ProjectIndex,
    actual: &DartType,
    actual_name: &str,
    expected: &str,
    expected_args: &[DartType],
) -> Option<bool> {
    let actual_view = if expected == "Iterable" && matches!(actual_name, "List" | "Set") {
        actual.clone()
    } else if let Some(view) = index.instantiated_supertype(actual, expected) {
        view
    } else {
        return Some(false);
    };
    if !is_closed(index, &actual_view) {
        return None;
    }
    let DartType::Named { args, .. } = actual_view else {
        return None;
    };
    for (actual, expected) in args.iter().zip(expected_args) {
        if !closed_subtype(index, actual, expected)? {
            return Some(false);
        }
    }
    Some(args.len() == expected_args.len())
}

fn named(ty: &DartType, expected: &str) -> bool {
    matches!(ty, DartType::Named { name, args, .. } if name == expected && args.is_empty())
}

fn nonnullable(ty: &DartType) -> &DartType {
    if let DartType::Nullable(inner) = ty {
        inner
    } else {
        ty
    }
}

pub(super) fn runtime_type_field() -> TypeField {
    TypeField {
        name: TYPE_NAME.to_owned(),
        ty: "string".to_owned(),
        constraint: None,
        effects: None,
    }
}

pub(super) fn runtime_type_assignment(name: &str) -> FieldAssignment {
    FieldAssignment {
        name: TYPE_NAME.to_owned(),
        value: Expr::Str(name.to_owned()),
    }
}

pub(super) fn runtime_type_of(value: Expr) -> Expr {
    Expr::FieldAccess {
        target: Box::new(value),
        field: TYPE_NAME.to_owned(),
    }
}

pub(super) fn matches_runtime_type(value: Expr, members: Vec<String>, negated: bool) -> Expr {
    let mut arms: Vec<_> = members
        .into_iter()
        .map(|name| MatchArm {
            pattern: Pattern::Literal(Box::new(Expr::Str(name))),
            body: Expr::Bool(!negated),
        })
        .collect();
    arms.push(MatchArm {
        pattern: Pattern::Wildcard,
        body: Expr::Bool(negated),
    });
    Expr::Match {
        value: Box::new(runtime_type_of(value)),
        arms,
    }
}
