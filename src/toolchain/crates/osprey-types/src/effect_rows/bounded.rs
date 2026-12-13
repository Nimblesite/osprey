//! Bounded integer descent for `div` [ERR-DEADLINE], proposed in `740b09747`
//! and not yet signed 3/3 (`docs/plans/error-model.md`): a self-call
//! terminates when one fixed integer parameter steps by one toward a bound
//! that is a literal or a parameter passed unchanged, inside the arm of a
//! strict guard (`p < b` for `p + 1`, `p > b` for `p - 1`). The distance to the
//! bound shrinks on every call (`strict_bounded_ascent_terminates`,
//! `signed_bounded_ascent_terminates`, `signed_bounded_descent_terminates` in
//! `src/toolchain/benchmarks/proof/error-model/RecursionDescentProofs.lean`). Equality-only guards, moving bounds and floats
//! stay `div`.
use super::Expr;
use osprey_ast::{MatchArm, Pattern};

/// Which way the guarded parameter must step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Direction {
    Up,
    Down,
}

/// The bound a guard compares against: a literal, or a parameter position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Bound {
    Literal(i64),
    Parameter(usize),
}

/// A strict comparison that holds in an arm: parameter `at` lies below
/// (`Up`) or above (`Down`) `bound`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Guard {
    pub(super) at: usize,
    pub(super) direction: Direction,
    pub(super) bound: Bound,
}

/// The truth of the condition in each arm of a boolean `match`: `true`,
/// `false`, or a catch-all (`_` or a lowercase binder) that takes the value the
/// earlier arms left.
pub(super) fn arm_truths(arms: &[MatchArm]) -> Vec<Option<bool>> {
    let mut seen = None;
    let mut truths = Vec::with_capacity(arms.len());
    for arm in arms {
        let truth = match &arm.pattern {
            Pattern::Literal(value) => match value.as_ref() {
                Expr::Bool(value) => Some(*value),
                _ => None,
            },
            Pattern::Wildcard => seen.map(|value: bool| !value),
            Pattern::Binding(_) if !arm.pattern.slot_binder().is_empty() => {
                seen.map(|value: bool| !value)
            }
            _ => None,
        };
        seen = seen.or(truth);
        truths.push(truth);
    }
    truths
}

/// The strict guard `condition` establishes when it evaluates to `holds`.
/// `parameter` maps a name to the parameter position it still holds whole,
/// and `integer` says whether that position has an integer type.
pub(super) fn guard(
    condition: &Expr,
    holds: bool,
    parameter: &impl Fn(&str) -> Option<usize>,
    integer: &impl Fn(usize) -> bool,
) -> Option<Guard> {
    let Expr::Binary {
        op, left, right, ..
    } = condition
    else {
        return None;
    };
    let relation = if holds { op.as_str() } else { negated(op)? };
    let oriented = |p: &Expr, b: &Expr, direction| {
        let at = name(p).and_then(parameter).filter(|at| integer(*at))?;
        let bound = bound(b, parameter, integer).filter(|b| *b != Bound::Parameter(at))?;
        Some(Guard {
            at,
            direction,
            bound,
        })
    };
    match relation {
        "<" => {
            oriented(left, right, Direction::Up).or_else(|| oriented(right, left, Direction::Down))
        }
        ">" => {
            oriented(left, right, Direction::Down).or_else(|| oriented(right, left, Direction::Up))
        }
        _ => None,
    }
}

/// The comparison that holds when `op` is false; only strict results count.
fn negated(op: &str) -> Option<&'static str> {
    match op {
        ">=" => Some("<"),
        "<=" => Some(">"),
        "<" => Some(">="),
        ">" => Some("<="),
        _ => None,
    }
}

fn bound(
    expression: &Expr,
    parameter: &impl Fn(&str) -> Option<usize>,
    integer: &impl Fn(usize) -> bool,
) -> Option<Bound> {
    match expression {
        Expr::Integer(value) => Some(Bound::Literal(*value)),
        Expr::Unary { op, operand } if op == "-" => match operand.as_ref() {
            Expr::Integer(value) => value.checked_neg().map(Bound::Literal),
            _ => None,
        },
        _ => name(expression)
            .and_then(parameter)
            .filter(|at| integer(*at))
            .map(Bound::Parameter),
    }
}

/// Whether `argument` is the guarded parameter stepped by one in `direction`:
/// `p + 1`, `1 + p`, `wrapAdd`/`satAdd` of `p` and 1 in either order up, and `p - 1`,
/// `wrapSub(p, 1)` or `satSub(p, 1)` down. Below a strict bound the step fits
/// the width (`signed_step_fits_width`), so wrapping and saturating agree with
/// `p + 1`.
pub(super) fn steps(
    argument: &Expr,
    guard: &Guard,
    parameter: &impl Fn(&str) -> Option<usize>,
    builtin: &impl Fn(&str) -> bool,
) -> bool {
    let is_p = |e: &Expr| name(e).and_then(parameter) == Some(guard.at);
    let one = |e: &Expr| matches!(e, Expr::Integer(1));
    match (argument, guard.direction) {
        (
            Expr::Binary {
                op, left, right, ..
            },
            Direction::Up,
        ) if op == "+" => is_p(left) && one(right) || one(left) && is_p(right),
        (
            Expr::Binary {
                op, left, right, ..
            },
            Direction::Down,
        ) if op == "-" => is_p(left) && one(right),
        (
            Expr::Call {
                function,
                arguments,
                ..
            },
            direction,
        ) => {
            let wanted: &[&str] = match direction {
                Direction::Up => &["wrapAdd", "satAdd"],
                Direction::Down => &["wrapSub", "satSub"],
            };
            let commutes = direction == Direction::Up;
            name(function).is_some_and(|called| wanted.contains(&called) && builtin(called))
                && match arguments.as_slice() {
                    [p, step] => is_p(p) && one(step) || commutes && one(p) && is_p(step),
                    _ => false,
                }
        }
        _ => false,
    }
}

fn name(expression: &Expr) -> Option<&str> {
    match expression {
        Expr::Identifier(name) => Some(name),
        _ => None,
    }
}
