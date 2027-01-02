//! The few Osprey expressions the Clojure flavor is lowered to. Every value a
//! Clojure program holds is an `any`, and the runtime in [`super::kernel`]
//! tests what it is. Implements [FLAVOR-CLOJURE-VALUES].
use osprey_ast::{Expr, MatchArm, Parameter, Pattern, Position, Stmt, TypeExpr};

/// The linkage name of `name` in `space`, which reads as `space::name` in a
/// message and which no program can write.
pub(super) fn linked(space: &str, name: &str) -> String {
    osprey_ast::symbol::mangle([space, name])
}

/// The linkage name of a bundled function.
pub(super) fn bundled(name: &str) -> String {
    linked(super::BUNDLED_NAMESPACE, name)
}

/// A call of the runtime function `function`.
pub(super) fn kernel(function: &str, arguments: Vec<Expr>) -> Expr {
    Expr::call(name(&bundled(function)), arguments)
}

pub(super) fn name(name: &str) -> Expr {
    Expr::Identifier(name.to_owned())
}

pub(super) fn text(text: &str) -> Expr {
    Expr::Str(text.to_owned())
}

/// `values` as the argument list the runtime takes.
pub(super) fn list(values: Vec<Expr>) -> Expr {
    Expr::List(values, None)
}

/// A literal as an `any`, so both arms of a branch have one type.
pub(super) fn held(literal: Expr) -> Expr {
    kernel(super::HOLDS_LITERAL, vec![literal])
}

pub(super) fn nil() -> Expr {
    kernel("nil", Vec::new())
}

fn any(position: Option<Position>) -> TypeExpr {
    TypeExpr {
        position,
        ..TypeExpr::named("any")
    }
}

/// The type of a function's arguments: a list of `any`.
fn arguments() -> TypeExpr {
    TypeExpr {
        generic_params: vec![any(None)],
        ..TypeExpr::named("List")
    }
}

pub(super) fn parameter(name: &str, position: Option<Position>) -> Parameter {
    Parameter {
        ty: Some(any(position)),
        ..untyped(name)
    }
}

fn untyped(name: &str) -> Parameter {
    Parameter {
        name: name.to_owned(),
        ty: None,
        inline_constraint: false,
    }
}

/// A closure the runtime calls with something it has no use for.
pub(super) fn delayed(parameter: &str, body: Expr, position: Position) -> Expr {
    lambda(untyped(parameter), body, position)
}

/// A closure over a function's arguments.
pub(super) fn over_arguments(name: &str, body: Expr, position: Position) -> Expr {
    let parameter = Parameter {
        ty: Some(arguments()),
        ..untyped(name)
    };
    lambda(parameter, body, position)
}

fn lambda(parameter: Parameter, body: Expr, position: Position) -> Expr {
    Expr::Lambda {
        parameters: vec![parameter],
        return_type: None,
        body: Box::new(body),
        position: Some(position),
    }
}

pub(super) fn binding(name: &str, value: Expr, position: Position) -> Stmt {
    Stmt::Let {
        name: name.to_owned(),
        mutable: false,
        ty: (name != "_").then(|| any(None)),
        value,
        doc: None,
        position: Some(position),
    }
}

pub(super) fn block(statements: Vec<Stmt>, value: Expr) -> Expr {
    if statements.is_empty() {
        return value;
    }
    Expr::Block {
        statements,
        value: Some(Box::new(value)),
        position: None,
    }
}

pub(super) fn branch(test: Expr, yes: Expr, no: Expr) -> Expr {
    Expr::Match {
        value: Box::new(test),
        arms: vec![
            literal_arm(Expr::Bool(true), yes),
            literal_arm(Expr::Bool(false), no),
        ],
    }
}

pub(super) fn literal_arm(literal: Expr, body: Expr) -> MatchArm {
    MatchArm {
        pattern: Pattern::Literal(Box::new(literal)),
        body,
    }
}

pub(super) fn function(
    name: String,
    parameters: Vec<Parameter>,
    body: Expr,
    position: Option<Position>,
) -> Stmt {
    Stmt::Function {
        name,
        type_params: Vec::new(),
        parameters,
        return_type: Some(any(position)),
        effects: Vec::new(),
        effect_tail: None,
        effect_row_present: false,
        body,
        doc: None,
        position,
    }
}
