use crate::testutil::{accepts, typecheck};
use osprey_syntax::Flavor;

const INVALID_DEFAULT: &[&str] = &[
    "let bad = abs(true)",
    "let bad = abs([1])",
    "let bad = abs(Success { value: 1 })",
    "let f = abs\nlet bad = f(\"text\")",
    "fn apply(f, x) = f(x)\nlet bad = apply(abs, true)",
];
const INVALID_ML: &[&str] = &[
    "bad = abs true",
    "bad = abs [1]",
    "bad = abs (Success(value = 1))",
    "f = abs\nbad = f \"text\"",
    "apply (f, x) = f x\nbad = apply (abs, true)",
];

#[test]
fn absolute_rejects_nonnumeric_values_without_fabricating_effect_errors() {
    for (flavor, sources) in [(Flavor::Default, INVALID_DEFAULT), (Flavor::Ml, INVALID_ML)] {
        for source in sources {
            let errors = typecheck(flavor, source);
            assert_eq!(errors.len(), 1, "{flavor:?}: {source}: {errors:?}");
            assert!(
                errors.iter().all(|error| error
                    .message
                    .starts_with("The operator `abs` works only on `int` or `float`")),
                "{errors:?}"
            );
        }
    }
}

#[test]
fn absolute_float_values_are_total_and_integer_values_still_require_policy() {
    for (flavor, total, fallible) in [
        (
            Flavor::Default,
            "let magnitude = abs\nlet x = magnitude(-1.5)",
            "let magnitude = abs\nlet x = magnitude(-9223372036854775808)",
        ),
        (
            Flavor::Ml,
            "magnitude = abs\nx = magnitude (-1.5)",
            "magnitude = abs\nx = magnitude (-9223372036854775808)",
        ),
    ] {
        accepts(flavor, total);
        let errors = typecheck(flavor, fallible);
        assert!(
            errors.iter().any(|error| error
                .message
                .contains("This file-level value uses arithmetic that can fail")),
            "{errors:?}"
        );
        assert!(
            errors.iter().any(|error| error
                .message
                .contains("Nothing handles `Arith.overflow` at program entry")),
            "{errors:?}"
        );
    }
}

/// A literal is proved total only against its own width's minimum: `abs` and
/// `intDiv(_, -1)` of `-128 : int8` overflow exactly as `i64::MIN` does at
/// `int`, while one above the minimum, or the same value at a wider type, is
/// total. [ARITH-EFFECT-DISCHARGE]
#[test]
fn narrow_minimums_are_not_proved_total() {
    let fallible = [
        (Flavor::Default, "let r: int8 = abs(-128)"),
        (Flavor::Default, "let r: int8 = intDiv(-128, -1)"),
        (Flavor::Default, "let r: int16 = abs(-32768)"),
        (Flavor::Default, "let r: int32 = intDiv(-2147483648, -1)"),
        (Flavor::Ml, "r : int8\nr = abs (-128)"),
        (Flavor::Ml, "r : int8\nr = intDiv (-128) (-1)"),
    ];
    for (flavor, source) in fallible {
        let errors = typecheck(flavor, source);
        assert!(
            errors.iter().any(|error| error
                .message
                .contains("Nothing handles `Arith.overflow` at program entry")),
            "{flavor:?}: {source}: {errors:?}"
        );
    }
    for (flavor, source) in [
        (Flavor::Default, "let r: int8 = abs(-127)"),
        (Flavor::Default, "let r: int16 = abs(-128)"),
        (Flavor::Default, "let r: int8 = intDiv(-127, -1)"),
        (Flavor::Default, "let r: int16 = intDiv(-128, -1)"),
        (Flavor::Ml, "r : int8\nr = abs (-127)"),
        (Flavor::Ml, "r : int16\nr = intDiv (-128) (-1)"),
        // An unsigned value has no negative minimum: `abs` is the identity and
        // `intDiv` has no `-1` divisor, so neither can overflow.
        (Flavor::Default, "let r: uint8 = abs(0)"),
        (Flavor::Default, "let r: uint8 = abs(255)"),
        (Flavor::Default, "let n: uint8 = 7\nlet r: uint8 = abs(n)"),
        (Flavor::Default, "let r: uint8 = intDiv(0, 3)"),
        (
            Flavor::Default,
            "let n: uint16 = 9\nlet r: uint16 = intDiv(n, 3)",
        ),
        (Flavor::Ml, "r : uint8\nr = abs 0"),
        (Flavor::Ml, "n : uint8\nn = 7\nr : uint8\nr = abs n"),
        (Flavor::Ml, "r : uint8\nr = intDiv 0 3"),
    ] {
        accepts(flavor, source);
    }
}
