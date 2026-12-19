//! [FLAVOR-DART-ARITH] `int` and `double` methods with Dart's result types:
//! a double's `floor()`, `ceil()`, `round()`, `truncate()` and `toInt()`
//! answer an `int`, raising Dart's `UnsupportedError` for NaN or an infinity;
//! the `*ToDouble()` variants stay `double`; `int.toDouble()` widens; and a
//! double `~/` truncates the quotient to an `int` (#710).
use super::ast::{DartArg, DartExpr};
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use super::stdlib_methods::unwrap_result;
use osprey_ast::Expr;

/// Dart's message for an int conversion of NaN or an infinity.
pub(super) const NOT_FINITE: &str = "UnsupportedError: Infinity or NaN toInt";

/// The Osprey float builtin a Dart rounding method names.
fn float_builtin(method: &str) -> Option<&'static str> {
    match method {
        "floor" | "floorToDouble" => Some("floor"),
        "ceil" | "ceilToDouble" => Some("ceil"),
        // Dart rounds a half away from zero; Osprey's `round` rounds it to even.
        "round" | "roundToDouble" => Some("dartRound"),
        "truncate" | "truncateToDouble" => Some("trunc"),
        _ => None,
    }
}

/// The Dart type a no-argument numeric method on an `int` or `double`
/// receiver answers.
pub(super) fn number_method_type(receiver: &str, method: &str) -> Option<&'static str> {
    match (receiver, method) {
        ("int" | "double", "toInt" | "floor" | "ceil" | "round" | "truncate") => Some("int"),
        ("int" | "double", "toDouble") => Some("double"),
        ("double", _) if method.ends_with("ToDouble") && float_builtin(method).is_some() => {
            Some("double")
        }
        _ => None,
    }
}

impl Lowerer<'_> {
    /// A no-argument method on an `int` or `double` receiver (`ty`).
    pub(super) fn lower_number_call(
        &mut self,
        target: &DartExpr,
        field: &str,
        args: &[DartArg],
        ty: &str,
    ) -> Option<Expr> {
        if !args.is_empty() {
            return None;
        }
        match (ty, field) {
            ("int", "toInt" | "floor" | "ceil" | "round" | "truncate") => {
                Some(self.lower_expr(target))
            }
            ("int", "toDouble") => Some(positional_call("toFloat", vec![self.lower_expr(target)])),
            ("double", "toDouble") => Some(self.lower_expr(target)),
            ("double", "toInt") => {
                let value = self.lower_expr(target);
                Some(self.float_to_int(value))
            }
            ("double", _) => {
                let builtin = float_builtin(field)?;
                let rounded = positional_call(builtin, vec![self.lower_expr(target)]);
                Some(if field.ends_with("ToDouble") {
                    rounded
                } else {
                    self.float_to_int(rounded)
                })
            }
            _ => None,
        }
    }

    /// Dart `a ~/ b` on doubles: the quotient truncated to an `int`.
    pub(super) fn lower_double_int_div(&mut self, left: Expr, right: Expr) -> Expr {
        let quotient = positional_call("floatDiv", vec![left, right]);
        self.float_to_int(positional_call("trunc", vec![quotient]))
    }

    /// A float that holds a whole number as an `int`, raising Dart's
    /// `UnsupportedError` for NaN or an infinity.
    fn float_to_int(&mut self, value: Expr) -> Expr {
        self.raises_null_check = true;
        unwrap_result(positional_call("floatToInt", vec![value]), NOT_FINITE)
    }
}
