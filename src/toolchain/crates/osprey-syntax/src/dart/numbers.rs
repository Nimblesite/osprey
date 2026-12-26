//! [FLAVOR-DART-ARITH] `int` and `double` methods with Dart's result types:
//! a double's `floor()`, `ceil()`, `round()`, `truncate()` and `toInt()`
//! answer an `int`, raising Dart's `UnsupportedError` for NaN or an infinity;
//! the `*ToDouble()` variants stay `double`; `int.toDouble()` widens; and a
//! double `~/` truncates the quotient to an `int` (#710). `sign`, `abs()` and
//! `clamp(lo, hi)` keep the receiver's type, `clamp` raising Dart's
//! `ArgumentError` when `lo > hi`; an int's `isEven` and `isOdd` test `% 2`
//! (#729).
use super::ast::{DartArg, DartExpr, DartType};
use super::lower::Lowerer;
use super::lower_expr::finish_block;
use super::lower_forms::{bin_op, let_stmt, positional_call};
use super::nullable::raise_string;
use super::stdlib_methods::unwrap_result;
use crate::desugar::bool_match;
use osprey_ast::{Expr, Position};

/// Dart's message for an int conversion of NaN or an infinity.
pub(super) const NOT_FINITE: &str = "Unsupported operation: Infinity or NaN toInt";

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
        ("int" | "double", "toInt" | "floor" | "ceil" | "round" | "truncate")
        | ("int", "abs" | "sign" | "clamp") => Some("int"),
        ("int" | "double", "toDouble") | ("double", "abs" | "sign" | "clamp") => Some("double"),
        ("int", "isEven" | "isOdd") => Some("bool"),
        ("double", _) if method.ends_with("ToDouble") && float_builtin(method).is_some() => {
            Some("double")
        }
        _ => None,
    }
}

/// Whether an int literal is a `double` in a place of type `ty`: Dart reads it
/// by the type it is wanted at.
pub(super) fn takes_double(ty: Option<&DartType>) -> bool {
    matches!(
        ty.map(DartType::non_nullable),
        Some(DartType::Named { name, .. }) if matches!(name.as_str(), "double" | "num")
    )
}

/// `value` where a `double` is wanted, when that changes it: an int literal is
/// the double it denotes, also negated and in either branch of a choice. A
/// literal that a double may not hold exactly stays as it is.
pub(super) fn as_double(value: &DartExpr) -> Option<DartExpr> {
    match value {
        DartExpr::Int(n) => i32::try_from(*n)
            .ok()
            .map(|exact| DartExpr::Float(f64::from(exact))),
        DartExpr::Unary { op, operand } if op == "-" => {
            matches!(operand.as_ref(), DartExpr::Int(_)).then_some(())?;
            Some(DartExpr::Unary {
                op: op.clone(),
                operand: Box::new(as_double(operand)?),
            })
        }
        DartExpr::Binary {
            op,
            left,
            right,
            pos,
        } if op == "??" => Some(DartExpr::Binary {
            op: op.clone(),
            left: left.clone(),
            right: Box::new(as_double(right)?),
            pos: *pos,
        }),
        DartExpr::Ternary {
            cond,
            then_expr,
            else_expr,
        } => {
            let sides = [then_expr, else_expr].map(|side| as_double(side));
            sides.iter().any(Option::is_some).then_some(())?;
            let [then_side, else_side] = sides;
            Some(DartExpr::Ternary {
                cond: cond.clone(),
                then_expr: then_side.map_or_else(|| then_expr.clone(), Box::new),
                else_expr: else_side.map_or_else(|| else_expr.clone(), Box::new),
            })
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
        match (ty, field, args) {
            (_, "clamp", [lo, hi]) if lo.name.is_none() && hi.name.is_none() => {
                return Some(self.lower_clamp(target, &lo.value, &hi.value, ty == "double"));
            }
            ("double", "abs", []) => {
                return Some(positional_call("abs", vec![self.lower_expr(target)]));
            }
            (_, _, []) => {}
            _ => return None,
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

    /// A getter on an `int` or `double` receiver (`ty`): `sign`, `isEven`,
    /// `isOdd`.
    pub(super) fn lower_number_field(
        &mut self,
        target: &DartExpr,
        field: &str,
        ty: &str,
    ) -> Option<Expr> {
        let zero = |double: bool| {
            if double {
                Expr::Float(0.0)
            } else {
                Expr::Integer(0)
            }
        };
        match (ty, field) {
            (_, "sign") => {
                let double = ty == "double";
                let (one, minus) = if double {
                    (Expr::Float(1.0), Expr::Float(-1.0))
                } else {
                    (Expr::Integer(1), Expr::Integer(-1))
                };
                let mut statements = Vec::new();
                let value = self.lower_expr(target);
                let x = self.number_temp(value, &mut statements);
                let below =
                    bool_match(bin_op("<", x.clone(), zero(double), None), minus, x.clone());
                let sign = bool_match(bin_op(">", x, zero(double), None), one, below);
                Some(finish_block(statements, Some(sign), Position::default()))
            }
            ("int", "isEven" | "isOdd") => {
                let rem = bin_op("%", self.lower_expr(target), Expr::Integer(2), None);
                let op = if field == "isEven" { "==" } else { "!=" };
                Some(bin_op(op, rem, zero(false), None))
            }
            _ => None,
        }
    }

    /// `x.clamp(lo, hi)`: receiver, then bounds, each once; Dart's
    /// `ArgumentError` when `lo > hi`, else the nearest bound or `x`.
    fn lower_clamp(
        &mut self,
        target: &DartExpr,
        lo: &DartExpr,
        hi: &DartExpr,
        double: bool,
    ) -> Expr {
        let mut statements = Vec::new();
        let mut temp = |this: &mut Self, e: &DartExpr| {
            let value = this.lower_numeric_arg(e, double);
            this.number_temp(value, &mut statements)
        };
        let (x, lo, hi) = (temp(self, target), temp(self, lo), temp(self, hi));
        self.raises_null_check = true;
        let message = bin_op(
            "+",
            Expr::Str("Invalid argument(s): ".to_owned()),
            positional_call(
                if double { "dartDoubleText" } else { "toString" },
                vec![lo.clone()],
            ),
            None,
        );
        let within = bool_match(
            bin_op(">", x.clone(), hi.clone(), None),
            hi.clone(),
            x.clone(),
        );
        let clamped = bool_match(bin_op("<", x, lo.clone(), None), lo.clone(), within);
        let checked = bool_match(bin_op(">", lo, hi, None), raise_string(message), clamped);
        finish_block(statements, Some(checked), Position::default())
    }

    /// `value` bound once to a fresh temporary, read back by name.
    fn number_temp(&mut self, value: Expr, statements: &mut Vec<osprey_ast::Stmt>) -> Expr {
        self.synth_seq = self.synth_seq.saturating_add(1);
        let name = format!("__dart#num_{}", self.synth_seq);
        statements.push(let_stmt(&name, value, None));
        Expr::Identifier(name)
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
