//! The multiplicity axis's compile-time obligations.
//!
//! [`Multiplicity`] rides on the operation declaration, so every mention of an
//! operation in every row carries how many times its request may be answered.
//! This module turns that declaration into the rejections it buys: the affine
//! rule on a `once` arm and the no-`resume` rule on an `abort` arm. `many` is
//! rejected at its declaration ([MULTI-DEFERRED]).
//!
//! The purely syntactic rules live here; the handle-site rules that need the
//! handled expression's effect row are driven from
//! [`effect_rows`](crate::effect_rows), which is the pass that already builds
//! it. Implements [MULTI-HANDLE].

use crate::TypeError;
use osprey_ast::{resumes_on_one_path, HandlerArm, Multiplicity, OperationTable, Program};

/// The declared-operation index. It lives in `osprey-ast` beside
/// [`Multiplicity`], so the checker and the per-target capability gate read one
/// table rather than two that can disagree about the same program.
#[derive(Debug, Default)]
pub(crate) struct OperationAxis {
    table: OperationTable,
}

impl OperationAxis {
    /// Index every effect declaration.
    pub(crate) fn collect(program: &Program) -> Self {
        Self {
            table: OperationTable::collect(program),
        }
    }

    /// How many times `effect.operation` may be answered ([MULTI-COMPAT]).
    pub(crate) fn multiplicity_of(&self, effect: &str, operation: &str) -> Multiplicity {
        self.table.multiplicity_of(effect, operation)
    }
}

/// Every obligation one handler arm owes its operation's declared
/// multiplicity. A `many` declaration was already rejected where it was
/// written ([MULTI-DEFERRED]), so its arms owe nothing more here.
/// Implements [MULTI-HANDLE].
pub(crate) fn arm_errors(axis: &OperationAxis, effect: &str, arm: &HandlerArm) -> Vec<TypeError> {
    let operation = &arm.operation;
    let at = |message: String| vec![TypeError::new(message).with_pos(arm.position)];
    let resumes = resumes_on_one_path(&arm.body);
    match axis.multiplicity_of(effect, operation) {
        Multiplicity::Once if resumes > 1 => at(once_message(effect, operation)),
        Multiplicity::Abort if resumes > 0 => at(abort_message(effect, operation)),
        Multiplicity::Abort => at(unimplemented_abort(effect, operation)),
        Multiplicity::Once | Multiplicity::Many => Vec::new(),
    }
}

/// Affine, not linear: zero resumptions stay legal, and two on DIFFERENT
/// branches of a `match` are one apiece on their own path. Implements
/// [MULTI-HANDLE-ONCE].
fn once_message(effect: &str, operation: &str) -> String {
    format!(
        "The handler arm for `{effect}.{operation}` may resume more than once, but `{effect}.{operation}` is declared `once`. Make the arm resume at most once on each path."
    )
}

/// An `abort` arm's value answers the whole region and the `perform` never
/// returns, so a continuation it could resume does not exist. Implements
/// [MULTI-HANDLE-ABORT].
fn abort_message(effect: &str, operation: &str) -> String {
    format!(
        "The handler arm for `{effect}.{operation}` calls `resume`, but `{effect}.{operation}` is declared `abort`, so there is nothing to resume. Return the answer from the arm instead."
    )
}

/// An `abort` arm reads its mode from the DECLARATION, so a `resume`-free arm
/// must abandon the region rather than substitute its value ([MULTI-HANDLE-ABORT-MODE]).
/// Abandoning needs the unwinding [MULTI-COST-ABORT] requires — `finally` arms
/// run and the discarded frames' owned operands released — which
/// the structured-concurrency work in docs/plans/algebraic-effects-and-structured-concurrency.md
/// has yet to build. Compiling the arm
/// under the substituting rule would make the `perform` RETURN, which is the
/// opposite of what the declaration says. Implements [MULTI-COST].
fn unimplemented_abort(effect: &str, operation: &str) -> String {
    format!(
        "`{effect}.{operation}` is declared `abort`, but abandoning a region does not yet unwind it: \
the discarded frames' owned operands are not released \
(docs/specs/language/0017-AlgebraicEffects.md, EFFECTS-FINALIZATION)"
    )
}
