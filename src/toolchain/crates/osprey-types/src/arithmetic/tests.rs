use super::fold_arithmetic;
use crate::numeric::Numeric;
use crate::testutil::typecheck;
use osprey_ast::Position;
use osprey_syntax::Flavor;

/// [ARITH-EFFECT-CONST] One overflowing fold is one located diagnostic,
/// however many constant expressions enclose it.
#[test]
fn a_nested_constant_overflow_is_reported_once_at_its_operator() {
    for (flavor, source, column) in [
        (
            Flavor::Default,
            "print(((9223372036854775807 + 1) * 2) - 3)\n",
            28,
        ),
        (
            Flavor::Ml,
            "print (((9223372036854775807 + 1) * 2) - 3)\n",
            29,
        ),
    ] {
        let errors = typecheck(flavor, source);
        let overflow: Vec<_> = errors
            .iter()
            .filter(|e| e.message == "The constant arithmetic `9223372036854775807 + 1` overflows `int`. Use smaller values or a wider type.")
            .collect();
        assert_eq!(overflow.len(), 1, "{flavor}: {errors:?}");
        assert_eq!(
            overflow.first().and_then(|e| e.position),
            Some(Position { line: 1, column }),
            "{flavor}: {errors:?}"
        );
    }
}

/// [ARITH-EFFECT-DISCHARGE] A float literal divisor proves totality only when it
/// stays nonzero at the operand's target width (`1.0e-10` underflows to `0` in
/// `float16`; `1.0e-46` underflows to `0` in `float32`).
#[test]
fn narrow_float_literal_divisors_that_round_to_zero_require_arith() {
    assert!(!Numeric::FLOAT16.is_nonzero_float_literal(1.0e-10));
    assert!(!Numeric::FLOAT16.is_nonzero_float_literal(f64::from_bits(0x3e60_0000_0000_0000)));
    assert!(Numeric::FLOAT16.is_nonzero_float_literal(1.0e-4));
    assert!(!Numeric::FLOAT32.is_nonzero_float_literal(1.0e-46));
    assert!(Numeric::FLOAT32.is_nonzero_float_literal(1.0e-30));
    assert!(Numeric::FLOAT.is_nonzero_float_literal(1.0e-46));
    for (flavor, source) in [
        (
            Flavor::Default,
            "fn bad16(x: float16) -> float16 ![] = x / 0.0000000001\n\
             fn bad16rem(x: float16) -> float16 ![] = x % 0.0000000001\n\
             fn bad32(x: float32) -> float32 ![] = x / 0.0000000000000000000000000000000000000000000001\n\
             fn bad32rem(x: float32) -> float32 ![] = x % 0.0000000000000000000000000000000000000000000001\n\
             fn ok16(x: float16) -> float16 ![] = x / 0.0001\n\
             fn ok32(x: float32) -> float32 ![] = x / 0.000000000000000000000000000001\n\
             fn ok64(x: float) -> float ![] = x / 0.0000000000000000000000000000000000000000000001\n",
        ),
        (
            Flavor::Ml,
            "bad16 : float16 -> float16 ![]\n\
             bad16 x = x / 0.0000000001\n\
             bad16rem : float16 -> float16 ![]\n\
             bad16rem x = x % 0.0000000001\n\
             bad32 : float32 -> float32 ![]\n\
             bad32 x = x / 0.0000000000000000000000000000000000000000000001\n\
             bad32rem : float32 -> float32 ![]\n\
             bad32rem x = x % 0.0000000000000000000000000000000000000000000001\n\
             ok16 : float16 -> float16 ![]\n\
             ok16 x = x / 0.0001\n\
             ok32 : float32 -> float32 ![]\n\
             ok32 x = x / 0.000000000000000000000000000001\n\
             ok64 : float -> float ![]\n\
             ok64 x = x / 0.0000000000000000000000000000000000000000000001\n",
        ),
    ] {
        let errors = typecheck(flavor, source);
        let messages: Vec<&str> = errors.iter().map(|e| e.message.as_str()).collect();
        for name in ["bad16", "bad16rem", "bad32", "bad32rem"] {
            assert!(
                messages.iter().any(|m| m.contains(name)),
                "{flavor}: expected Arith error for `{name}`, got {messages:?}"
            );
        }
        for name in ["ok16", "ok32", "ok64"] {
            assert!(
                !messages.iter().any(|m| m.contains(name)),
                "{flavor}: expected `{name}` to be total, got {messages:?}"
            );
        }
    }
}

/// The `int`s where a fold changes its answer: both ends, their neighbours, zero and its neighbours, and a spread
/// of magnitudes between.
const EDGES: [i64; 15] = [
    i64::MIN,
    i64::MIN + 1,
    -4_611_686_018_427_387_905,
    -3_037_000_500,
    -7,
    -2,
    -1,
    0,
    1,
    2,
    7,
    3_037_000_500,
    4_611_686_018_427_387_904,
    i64::MAX - 1,
    i64::MAX,
];

/// What `left op right` is in whole numbers too wide to overflow; `None` where the checker leaves it to run time.
fn exact(op: &str, left: i64, right: i64) -> Option<i128> {
    let (wide_left, wide_right) = (i128::from(left), i128::from(right));
    match op {
        "+" => Some(wide_left + wide_right),
        "-" => Some(wide_left - wide_right),
        "*" => Some(wide_left * wide_right),
        "%" if right != 0 => Some(wide_left % wide_right),
        _ => None,
    }
}

/// [ARITH-EFFECT-CONST] [MATH-CODE-RUST] On every pair of edge values, a constant `+`, `-`, `*` or `%` folds to
/// the exact answer when that is an `int`, and is refused with the overflow diagnostic when it is not. The
/// expected answers come from 128-bit arithmetic, not from the folding code.
#[test]
fn every_constant_operator_folds_to_the_exact_answer_or_reports_overflow() {
    let literal = |value| Box::new(osprey_ast::Expr::Integer(value));
    for op in ["+", "-", "*", "%"] {
        for left in EDGES {
            for right in EDGES {
                let expr = osprey_ast::Expr::Binary {
                    op: op.to_owned(),
                    left: literal(left),
                    right: literal(right),
                    position: None,
                };
                let folded = fold_arithmetic(&expr);
                match exact(op, left, right).map(i64::try_from) {
                    None => assert_eq!(folded, Ok(None), "{left} {op} {right}"),
                    Some(Ok(value)) => {
                        assert_eq!(folded, Ok(Some(osprey_ast::Expr::Integer(value))), "{left} {op} {right}");
                    }
                    Some(Err(_)) => assert_eq!(
                        folded,
                        Err(format!(
                            "The constant arithmetic `{left} {op} {right}` overflows `int`. Use smaller values or a wider type."
                        )),
                    ),
                }
            }
        }
    }
}

/// [ARITH-EFFECT-CONST] [MATH-CODE-RUST] A constant negation is exact for every edge value but the least `int`,
/// whose negation is reported.
#[test]
fn every_constant_negation_is_exact_or_reports_overflow() {
    for value in EDGES {
        let expr = osprey_ast::Expr::Unary {
            op: "-".to_owned(),
            operand: Box::new(osprey_ast::Expr::Integer(value)),
        };
        let expected = match i64::try_from(-i128::from(value)) {
            Ok(negated) => Ok(Some(osprey_ast::Expr::Integer(negated))),
            Err(_) => Err(format!(
                "The constant arithmetic `-({value})` overflows `int`. Use smaller values or a wider type."
            )),
        };
        assert_eq!(fold_arithmetic(&expr), expected, "-({value})");
    }
}
