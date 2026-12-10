//! Dart's numeric semantics at a Dart entry point ([FLAVOR-DART-ARITH]).
//! Osprey integer `+ - *` request `Arith.overflow` and every `/` requests
//! `Arith.divideByZero` on a zero divisor ([ARITH-EFFECTS]); Dart instead
//! wraps native `int` arithmetic to 64-bit two's complement and gives IEEE
//! results for double division. The entry `main` handles both with Dart's
//! answer. Integer `%` by zero throws in Dart, so `remainderByZero` stays
//! unhandled and such a program is rejected, unless the batch calls stored
//! functions through effect rows ([FLAVOR-DART-FIELD-ROWS]): a row admits the
//! whole of `Arith`, so there the entry throws as Dart does.
use crate::Parsed;
use osprey_ast::{Expr, HandlerArm, Position, Stage, Stmt};

/// Synthetic handler site, clear of the Dart error handlers' columns.
const ARITH_HANDLER_COLUMN: u32 = 210_000;

/// Dart's double result of `lhs / 0` or `lhs % 0`.
const DIVIDE_BY_ZERO_FN: &str = "__dartDivideByZero";

/// `x % 0.0` is NaN; `x / 0.0` is infinity signed like `x`, or NaN for a zero
/// or NaN `x` (the payload omits the divisor's sign, so `x / -0.0` takes `x`'s).
/// Infinity is `exp(1000.0)`: float arithmetic is total, so no effect recurs.
const DIVIDE_BY_ZERO_SOURCE: &str = "fn __dartDivideByZero(op: string, lhs: float) -> float = {
    let inf = exp(1000.0)
    match op == \"/\" && lhs > 0.0 {
        true => inf
        false => match op == \"/\" && lhs < 0.0 {
            true => 0.0 - inf
            false => 0.0 * inf
        }
    }
}
";

/// Wrap the entry `main` in Dart's arithmetic policy and declare its helper.
pub(super) fn install(statements: &mut Vec<Stmt>) {
    let Some(body) = statements.iter_mut().find_map(|stmt| match stmt {
        Stmt::Function { name, body, .. } if name == "main" => Some(body),
        _ => None,
    }) else {
        return;
    };
    *body = arith_handler(std::mem::replace(body, unit()));
    let helper = crate::parse_program_with_flavor(DIVIDE_BY_ZERO_SOURCE, crate::Flavor::Default);
    drop(statements.splice(0..0, helper.program.statements));
}

/// Make the Dart entry's `main` answer `%` by zero with Dart's
/// `IntegerDivisionByZeroException`. `true` when there is such a `main`.
pub(super) fn throw_on_remainder_by_zero(
    outputs: &mut [Parsed],
    sources: &[(&str, Option<super::library::DartLibrary<'_>>)],
) -> bool {
    let arms = super::mutable_store::find_entry_index(outputs, sources)
        .and_then(|entry| outputs.get_mut(entry))
        .and_then(|output| main_arith_arms(&mut output.program.statements));
    let Some(arms) = arms else {
        return false;
    };
    arms.push(HandlerArm {
        operation: "remainderByZero".to_owned(),
        params: vec!["_".to_owned()],
        body: super::nullable::raise_error("IntegerDivisionByZeroException"),
        position: None,
    });
    true
}

/// The arms of the `Arith` handler [`install`] wrapped a `main` in, wherever
/// the entry declares it: at the top level, in its namespace, or in a module.
fn main_arith_arms(statements: &mut [Stmt]) -> Option<&mut Vec<HandlerArm>> {
    statements.iter_mut().find_map(|stmt| match stmt {
        Stmt::Namespace { body, .. } => main_arith_arms(body),
        Stmt::Module { body, .. } => body
            .iter_mut()
            .find_map(|item| main_arith_arms(std::slice::from_mut(item.declaration.as_mut()))),
        Stmt::Function { name, body, .. } if name == "main" => match body {
            Expr::Handler { effect, arms, .. } if effect == osprey_ast::ARITH_EFFECT => Some(arms),
            _ => None,
        },
        _ => None,
    })
}

fn arith_handler(body: Expr) -> Expr {
    let ident = |name: &str| Expr::Identifier(name.to_owned());
    let params = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect();
    Expr::Handler {
        stage: Stage::Dynamic,
        effect: "Arith".to_owned(),
        arms: vec![
            HandlerArm {
                operation: "overflow".to_owned(),
                params: params(&["_", "_", "_", "wrapped"]),
                body: ident("wrapped"),
                position: None,
            },
            HandlerArm {
                operation: "divideByZero".to_owned(),
                params: params(&["op", "lhs"]),
                body: Expr::Call {
                    function: Box::new(ident(DIVIDE_BY_ZERO_FN)),
                    arguments: vec![ident("op"), ident("lhs")],
                    named_arguments: Vec::new(),
                },
                position: None,
            },
        ],
        return_clause: None,
        finally: None,
        body: Box::new(body),
        position: Some(Position {
            line: 1,
            column: ARITH_HANDLER_COLUMN,
        }),
    }
}

fn unit() -> Expr {
    Expr::Block {
        statements: Vec::new(),
        value: None,
        position: None,
    }
}
