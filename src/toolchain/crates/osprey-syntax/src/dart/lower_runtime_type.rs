//! Nominal runtime identity of non-generic Dart vtable instances.
use osprey_ast::{Expr, FieldAssignment, MatchArm, Pattern, TypeField};

// '#' cannot occur in a Dart identifier.
const TYPE_NAME: &str = "__dart#typeName";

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
