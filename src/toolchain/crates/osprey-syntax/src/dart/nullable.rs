//! Dart's nullable values over Osprey's `Result<T, Unit>` ([FLAVOR-DART-NULLABLE]):
//! `null` is the error case, a present value is `Success`, so a plain `T`
//! already satisfies `T?` at every value site.
use super::ast::DartExpr;
use osprey_ast::{Expr, FieldAssignment, MatchArm, Pattern, Stmt};

/// `null`: the absent case of `Result<T, Unit>`.
pub(super) fn null_expr() -> Expr {
    Expr::TypeConstructor {
        name: "Error".to_owned(),
        type_args: Vec::new(),
        fields: vec![FieldAssignment {
            name: "message".to_owned(),
            value: Expr::Block {
                statements: Vec::new(),
                value: None,
                position: None,
            },
        }],
    }
}

/// The operand compared with a literal `null` in `a == null`, `null != a` and
/// the like, with whether the comparison asks for presence (`!=`).
pub(super) fn null_test<'e>(
    op: &str,
    left: &'e DartExpr,
    right: &'e DartExpr,
) -> Option<(&'e DartExpr, bool)> {
    let present = match op {
        "==" => false,
        "!=" => true,
        _ => return None,
    };
    match (left, right) {
        (operand, DartExpr::Null) | (DartExpr::Null, operand) => Some((operand, present)),
        _ => None,
    }
}

/// `true` when `value` holds a value and `present`, or is absent and not `present`.
pub(super) fn presence(value: Expr, present: bool) -> Expr {
    let arm = |name: &str, answer: bool| MatchArm {
        pattern: Pattern::Constructor {
            name: name.to_owned(),
            fields: Vec::new(),
            sub_patterns: Vec::new(),
        },
        body: Expr::Bool(answer),
    };
    Expr::Match {
        value: Box::new(value),
        arms: vec![arm("Success", present), arm("Error", !present)],
    }
}

/// The per-file helper that lifts a branch into `T?`: a plain `T` coerces to
/// `Success` at its parameter, an existing `T?` passes through unchanged.
const LIFT_FN: &str = "__dartNullable";

/// `value` lifted into `T?` through [`LIFT_FN`].
pub(super) fn lift(value: Expr) -> Expr {
    Expr::Call {
        function: Box::new(Expr::Identifier(LIFT_FN.to_owned())),
        arguments: vec![value],
        named_arguments: Vec::new(),
    }
}

/// The declaration of [`LIFT_FN`], emitted once into each file that uses it.
pub(super) fn lift_declaration() -> Vec<Stmt> {
    let source = format!("fn {LIFT_FN}<T>(value: Result<T, Unit>) -> Result<T, Unit> = value\n");
    crate::parse_program_with_flavor(&source, crate::Flavor::Default)
        .program
        .statements
}

/// `target?.rest`: `rest` with `binder` bound to the present value, else `null`.
pub(super) fn null_aware(target: Expr, binder: &str, rest: Expr) -> Expr {
    let arm = |name: &str, fields: Vec<String>, body: Expr| MatchArm {
        pattern: Pattern::Constructor {
            name: name.to_owned(),
            fields,
            sub_patterns: Vec::new(),
        },
        body,
    };
    Expr::Match {
        value: Box::new(target),
        arms: vec![
            arm("Success", vec![binder.to_owned()], lift(rest)),
            arm("Error", Vec::new(), null_expr()),
        ],
    }
}

/// Ternary branches where one side is a literal `null`: the other side is
/// lifted so both arms are `T?`.
pub(super) fn null_branches(then_expr: &DartExpr, else_expr: &DartExpr) -> (bool, bool) {
    match (then_expr, else_expr) {
        (DartExpr::Null, DartExpr::Null) => (false, false),
        (DartExpr::Null, _) => (false, true),
        (_, DartExpr::Null) => (true, false),
        _ => (false, false),
    }
}
