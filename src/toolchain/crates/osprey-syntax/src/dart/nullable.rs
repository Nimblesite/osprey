//! Dart's nullable values over Osprey's `Result<T, Unit>` ([FLAVOR-DART-NULLABLE]):
//! `null` is the error case, a present value is `Success`, so a plain `T`
//! already satisfies `T?` at every value site.
use super::ast::DartExpr;
use osprey_ast::{Expr, FieldAssignment, MatchArm, Pattern};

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
