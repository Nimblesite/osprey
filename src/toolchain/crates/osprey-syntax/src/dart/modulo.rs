//! [FLAVOR-DART-MODULO] Dart `%` is Euclidean modulo: the result is never
//! negative (`-30 % 360 == 330`, `30 % -360 == 30`), unlike the C remainder
//! Osprey's `%` computes (#735). An `int` keeps Osprey's checked `%`, so a zero
//! divisor still raises `Arith.remainderByZero`, then moves a negative
//! remainder up by `|b|`; a `double` uses `fmod` the same way, so a zero
//! divisor gives NaN as in Dart.
use super::ast::DartType;
use super::lower_forms::{let_stmt, positional_call};
use osprey_ast::Expr;

const LEFT: &str = "__dart#mod_left";
const RIGHT: &str = "__dart#mod_right";

/// Dart `left % right`, chosen by the operands' static types.
pub(super) fn lower_dart_modulo(
    left_hint: Option<&DartType>,
    right_hint: Option<&DartType>,
    left: Expr,
    right: Expr,
) -> Expr {
    if is_double(left_hint, &left) || is_double(right_hint, &right) {
        return positional_call("dartFloatMod", vec![left, right]);
    }
    // A literal divisor stays inline so the checker sees it is nonzero.
    let literal = matches!(right, Expr::Integer(_));
    let divisor = if literal {
        right.clone()
    } else {
        Expr::Identifier(RIGHT.to_owned())
    };
    let mut statements = vec![let_stmt(LEFT, left, None)];
    if !literal {
        statements.push(let_stmt(RIGHT, right, None));
    }
    let remainder = Expr::Binary {
        op: "%".to_owned(),
        left: Box::new(Expr::Identifier(LEFT.to_owned())),
        right: Box::new(divisor.clone()),
        position: None,
    };
    Expr::Block {
        statements,
        value: Some(Box::new(positional_call(
            "dartIntModSign",
            vec![remainder, divisor],
        ))),
        position: None,
    }
}

fn is_double(hint: Option<&DartType>, expr: &Expr) -> bool {
    matches!(
        hint.map(DartType::non_nullable),
        Some(DartType::Named { name, .. }) if name == "double"
    ) || match expr {
        Expr::Float(_) => true,
        Expr::Unary { operand, .. } => matches!(operand.as_ref(), Expr::Float(_)),
        _ => false,
    }
}
