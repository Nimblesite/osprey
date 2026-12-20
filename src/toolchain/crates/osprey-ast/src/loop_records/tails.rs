//! A self-call behind `||` or `&&` in tail position, made a plain tail call
//! [OPT-TAIL-SHORT-CIRCUIT] (#565).
//!
//! ```text
//! fn ok(xs, i, n) = i >= n || fine(xs, i) && ok(xs, i + 1, n)
//!     =>
//! fn ok(xs, i, n) = match i >= n {
//!     true => true
//!     false => match fine(xs, i) {
//!         true => ok(xs, i + 1, n)
//!         false => false
//!     }
//! }
//! ```
//!
//! `a || b` already means "`true` when `a`, else `b`", and `a && b` "`b` when
//! `a`, else `false`": the `match` says the same and leaves the self-call as
//! the last thing the function does, so it compiles to a loop.

use super::folds::{arm, fold_of};
use crate::{Expr, Pattern, Program, Stmt};

/// `program` with every such function rewritten, or `None` when none is.
pub(super) fn straighten(program: &Program) -> Option<Program> {
    let mut changed = false;
    let mut straight = program.clone();
    for statement in &mut straight.statements {
        if let Stmt::Function { name, body, .. } = statement {
            changed |= tail(body, name);
        }
    }
    changed.then_some(straight)
}

/// Rewrite the tail positions of `expression`; whether anything changed.
fn tail(expression: &mut Expr, function: &str) -> bool {
    crate::with_stack(|| match expression {
        Expr::Block {
            value: Some(value), ..
        } => tail(value, function),
        Expr::Match { arms, .. } => arms.iter_mut().fold(false, |changed, arm| {
            tail(&mut arm.body, function) | changed
        }),
        Expr::Binary { op, right, .. }
            if (op == "||" || op == "&&") && ends_in_self_call(right, function) =>
        {
            *expression = chosen(std::mem::replace(expression, Expr::Bool(false)));
            let _ = tail(expression, function);
            true
        }
        _ => false,
    })
}

/// `a || b` and `a && b` as the `match` on `a` each one means.
fn chosen(logic: Expr) -> Expr {
    let Expr::Binary {
        op, left, right, ..
    } = logic
    else {
        return logic;
    };
    let (when_true, when_false) = if op == "||" {
        (Expr::Bool(true), *right)
    } else {
        (*right, Expr::Bool(false))
    };
    Expr::Match {
        value: left,
        arms: vec![
            arm(Pattern::Literal(Box::new(Expr::Bool(true))), when_true),
            arm(Pattern::Literal(Box::new(Expr::Bool(false))), when_false),
        ],
    }
}

/// Whether a value `expression` can end in is a call of `function`.
fn ends_in_self_call(expression: &Expr, function: &str) -> bool {
    match expression {
        Expr::Call {
            function: callee, ..
        } if fold_of(expression).is_none() => {
            matches!(callee.as_ref(), Expr::Identifier(id) if id == function)
        }
        Expr::Block {
            value: Some(value), ..
        } => ends_in_self_call(value, function),
        Expr::Match { arms, .. } => arms
            .iter()
            .any(|arm| ends_in_self_call(&arm.body, function)),
        Expr::Binary { op, right, .. } if op == "||" || op == "&&" => {
            ends_in_self_call(right, function)
        }
        _ => false,
    }
}
