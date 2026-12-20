//! A fold over a filtered list, fused into one pass with no list in between
//! [OPT-FOLD-FILTER-FUSION] (#565).
//!
//! ```text
//! foldList(filterList(xs, fn(n) => n.at == i), seed, fn(acc, x) => step)
//!     =>
//! foldList(xs, seed, fn(acc, x) => match { let n = x  n.at == i } {
//!     true => step
//!     false => acc
//! })
//! ```
//!
//! The filter ran every test before the fold ran any step; fused, tests and
//! steps take turns. That is the same program only when a test can do nothing
//! but answer, so the test may read names and fields and compare them, and
//! nothing else: no call, no arithmetic that can fail.

use super::folds::{arm, binding, block, fold_of, ident};
use crate::freevars::{binds, free_idents};
use crate::{mutate, Expr, Parameter, Pattern, Program, Stmt};
use std::collections::BTreeSet;

/// The builtins the rewrite reads by name; a function that binds one is left alone.
const READ: [&str; 2] = ["foldList", "filterList"];

/// Operators that only answer: they cannot fail, allocate or run code.
const ANSWERS: [&str; 8] = ["==", "!=", "<", "<=", ">", ">=", "&&", "||"];

/// `program` with every qualifying fold fused, or `None` when none is.
pub(super) fn fuse(program: &Program) -> Option<Program> {
    let mut changed = false;
    let mut fused = program.clone();
    for statement in &mut fused.statements {
        let Stmt::Function {
            parameters, body, ..
        } = statement
        else {
            continue;
        };
        let rebound = READ
            .iter()
            .any(|name| binds(body, name) || parameters.iter().any(|p| p.name == *name));
        if !rebound {
            rewrite(body, &mut changed);
        }
    }
    changed.then_some(fused)
}

fn rewrite(expression: &mut Expr, changed: &mut bool) {
    crate::with_stack(|| {
        mutate::children_mut(expression, &mut |child| rewrite(child, changed));
        if let Some(replacement) = fused(expression) {
            *expression = replacement;
            *changed = true;
        }
    });
}

/// The fused fold, when `expression` is a fold over a filter with a test that
/// only answers and no name of the test meets a name of the step.
fn fused(expression: &Expr) -> Option<Expr> {
    let fold = fold_of(expression)?;
    let (kept, tested, test) = filter_of(fold.list?)?;
    let mut read = BTreeSet::new();
    free_idents(test, &mut read);
    let _ = read.remove(&tested.name);
    let clash = read.contains(&fold.accumulator.name)
        || read.contains(&fold.item.name)
        || fold.accumulator.name == fold.item.name
        || tested.name == fold.accumulator.name;
    if clash || !only_answers(test) {
        return None;
    }
    let item = ident(&fold.item.name);
    let asked = if tested.name == fold.item.name {
        test.clone()
    } else {
        block(vec![binding(&tested.name, item)], test.clone())
    };
    let step = Expr::Match {
        value: Box::new(asked),
        arms: vec![
            arm(
                Pattern::Literal(Box::new(Expr::Bool(true))),
                fold.step.clone(),
            ),
            arm(
                Pattern::Literal(Box::new(Expr::Bool(false))),
                ident(&fold.accumulator.name),
            ),
        ],
    };
    Some(refolded(expression, kept, step))
}

/// `expression`'s fold, reading `kept` and running `step`.
fn refolded(expression: &Expr, kept: &Expr, step: Expr) -> Expr {
    let mut fold = expression.clone();
    if let Expr::Call { arguments, .. } = &mut fold
        && let [source, _, Expr::Lambda { body, .. }] = arguments.as_mut_slice()
    {
        *source = kept.clone();
        **body = step;
    }
    fold
}

/// `filterList(kept, fn(tested) => test)`.
fn filter_of(source: &Expr) -> Option<(&Expr, &Parameter, &Expr)> {
    let Expr::Call {
        function,
        arguments,
        named_arguments,
    } = source
    else {
        return None;
    };
    let named = matches!(function.as_ref(), Expr::Identifier(id) if id == "filterList");
    let [kept, Expr::Lambda {
        parameters, body, ..
    }] = arguments.as_slice()
    else {
        return None;
    };
    let [tested] = parameters.as_slice() else {
        return None;
    };
    (named && named_arguments.is_empty()).then_some((kept, tested, body))
}

/// Whether `test` reads names and fields and compares them, and nothing else.
fn only_answers(test: &Expr) -> bool {
    match test {
        Expr::Integer(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) | Expr::Identifier(_) => {
            true
        }
        Expr::FieldAccess { target, .. } => only_answers(target),
        Expr::Binary {
            op, left, right, ..
        } => ANSWERS.contains(&op.as_str()) && only_answers(left) && only_answers(right),
        Expr::Unary { op, operand, .. } => op == "!" && only_answers(operand),
        _ => false,
    }
}
