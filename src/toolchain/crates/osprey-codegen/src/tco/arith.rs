//! Pure arithmetic summaries and non-negativity guards for checked-add TCO.

use crate::builder::Codegen;
use osprey_ast::{Expr, Parameter};
use std::collections::{BTreeSet, HashSet};

/// Pure integer function summaries recognised by checked-add accumulator TCO.
#[derive(Default)]
pub(crate) struct ArithSummaries {
    /// Monomorphic `(int, int) -> int` wrappers `fn f(a, b) = a + b`.
    pub(crate) add_wrappers: HashSet<String>,
    /// Monomorphic `(int, int) -> int` wrappers `fn f(a, b) = a % b`.
    pub(crate) rem_wrappers: HashSet<String>,
    /// Pure `(int) -> int` functions proven to preserve `x >= 0 => f(x) >= 0`
    /// without faulting (for example `fn div10(n) = intDiv(n, 10)`).
    pub(crate) nonneg_preservers: HashSet<String>,
}

pub(crate) fn is_int_type(ty: &osprey_types::Type) -> bool {
    matches!(ty, osprey_types::Type::Con { name, args } if name == osprey_types::names::INT && args.is_empty())
}

pub(crate) fn unwrap_block(mut expr: &Expr) -> &Expr {
    while let Expr::Block {
        statements,
        value: Some(inner),
        ..
    } = expr
    {
        if !statements.is_empty() {
            break;
        }
        expr = inner;
    }
    expr
}

fn has_all_int_sig(cg: &Codegen, name: &str, arity: usize) -> bool {
    cg.prog.return_type(name).is_some_and(is_int_type)
        && cg
            .prog
            .param_types(name)
            .is_some_and(|ts| ts.len() == arity && ts.iter().all(is_int_type))
}

fn is_binary_wrapper(params: &[Parameter], body: &Expr, expected_op: &str, commute: bool) -> bool {
    let Expr::Binary {
        op, left, right, ..
    } = unwrap_block(body)
    else {
        return false;
    };
    if op != expected_op {
        return false;
    }
    let [first, second] = params else {
        return false;
    };
    matches!(
        (unwrap_block(left), unwrap_block(right)),
        (Expr::Identifier(l), Expr::Identifier(r))
            if (l == &first.name && r == &second.name)
                || (commute && l == &second.name && r == &first.name)
    )
}

/// Record whether `name` is a pure `+`/`%` wrapper or non-negativity preserver.
pub(crate) fn record_arith_summary(
    cg: &mut Codegen,
    name: &str,
    params: &[Parameter],
    body: &Expr,
) {
    if params.len() == 2 && has_all_int_sig(cg, name, 2) {
        if is_binary_wrapper(params, body, "+", true) {
            let _ = cg.arith_summaries.add_wrappers.insert(name.to_owned());
        } else if is_binary_wrapper(params, body, "%", false) {
            let _ = cg.arith_summaries.rem_wrappers.insert(name.to_owned());
        }
    } else if let [only] = params
        && has_all_int_sig(cg, name, 1)
    {
        let nonneg = BTreeSet::from([only.name.clone()]);
        if is_pure_nonneg(body, &nonneg, &cg.arith_summaries) {
            let _ = cg.arith_summaries.nonneg_preservers.insert(name.to_owned());
        }
    }
}

fn is_pos_int_lit(expr: &Expr) -> bool {
    matches!(unwrap_block(expr), Expr::Integer(n) if *n > 0)
}

fn callee_name(mut expr: &Expr) -> Option<&str> {
    loop {
        match unwrap_block(expr) {
            Expr::Identifier(name) => return Some(name.as_str()),
            Expr::TypeApply { function, .. } => expr = function,
            _ => return None,
        }
    }
}

/// True when `expr` is pure (cannot fault or perform effects) and evaluates to
/// an `i64 >= 0` whenever every identifier in `nonneg` holds an `i64 >= 0`.
pub(crate) fn is_pure_nonneg(
    expr: &Expr,
    nonneg: &BTreeSet<String>,
    summaries: &ArithSummaries,
) -> bool {
    match unwrap_block(expr) {
        Expr::Integer(n) => *n >= 0,
        Expr::Identifier(id) => nonneg.contains(id),
        Expr::Binary {
            op, left, right, ..
        } if op == "%" => is_pos_int_lit(right) && is_pure_nonneg(left, nonneg, summaries),
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } if named_arguments.is_empty() => match (callee_name(function), arguments.as_slice()) {
            (Some(f), [a, b]) if f == "intDiv" || summaries.rem_wrappers.contains(f) => {
                is_pos_int_lit(b) && is_pure_nonneg(a, nonneg, summaries)
            }
            (Some(f), [a]) if summaries.nonneg_preservers.contains(f) => {
                is_pure_nonneg(a, nonneg, summaries)
            }
            _ => false,
        },
        _ => false,
    }
}

/// If boolean `expr` proves `param >= 0` on its `on_true` branch, return
/// `(param, on_true)`. For example `n < 10` returns `Some(("n", false))`.
pub(crate) fn guard_nonneg(expr: &Expr) -> Option<(&str, bool)> {
    let Expr::Binary {
        op, left, right, ..
    } = unwrap_block(expr)
    else {
        return None;
    };
    match (op.as_str(), unwrap_block(left), unwrap_block(right)) {
        ("<", Expr::Identifier(p), Expr::Integer(c)) if *c >= 0 => Some((p.as_str(), false)),
        ("<=", Expr::Identifier(p), Expr::Integer(c)) if *c >= -1 => Some((p.as_str(), false)),
        (">=", Expr::Identifier(p), Expr::Integer(c)) if *c >= 0 => Some((p.as_str(), true)),
        (">", Expr::Identifier(p), Expr::Integer(c)) if *c >= -1 => Some((p.as_str(), true)),
        (">", Expr::Integer(c), Expr::Identifier(p)) if *c >= 0 => Some((p.as_str(), false)),
        (">=", Expr::Integer(c), Expr::Identifier(p)) if *c >= -1 => Some((p.as_str(), false)),
        ("<=", Expr::Integer(c), Expr::Identifier(p)) if *c >= 0 => Some((p.as_str(), true)),
        ("<", Expr::Integer(c), Expr::Identifier(p)) if *c >= -1 => Some((p.as_str(), true)),
        _ => None,
    }
}
