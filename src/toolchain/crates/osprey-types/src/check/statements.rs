//! Type checking: statements.
use super::{unify, unify_assignable, Checker, Discard, Position, Stmt, Type, TypeEnv, TypeError};

impl Checker {
    pub(super) fn record_err(&mut self, e: TypeError, pos: Option<Position>) {
        self.errors.push(e.with_pos(pos));
    }

    /// Record the failure of a unification performed at the expression being
    /// inferred.
    fn record_unify(&mut self, outcome: Result<(), TypeError>) {
        if let Err(e) = outcome {
            self.record_err(e, self.expr_position);
        }
    }

    /// Unify and record any failure, located at the expression being
    /// inferred. Shared by the expr/pattern modules.
    pub(crate) fn push_unify(&mut self, a: &Type, b: &Type) {
        let outcome = unify(&mut self.ctx, a, b);
        self.record_unify(outcome);
    }

    /// [`crate::unify::unify_called`], recording any failure as [`Self::push_unify`] does.
    pub(crate) fn push_called(&mut self, wanted: &Type, held: &Type) {
        let outcome = crate::unify::unify_called(&mut self.ctx, wanted, held);
        self.record_unify(outcome);
    }

    /// Directional assignment-site unification, recording failures with the
    /// position of the expression being inferred. This may wrap a bare value
    /// in Success but never erase a Result error channel.
    ///
    /// A value that a relation still has to decide is assigned once it has
    /// ([`Self::assigned_late`]).
    pub(crate) fn push_assign(&mut self, expected: &Type, actual: &Type) {
        if self.assigned_late(expected, actual) {
            return;
        }
        let callback = self.callback_taking(expected, actual);
        self.assign_now(expected, callback.as_ref().unwrap_or(actual));
    }

    /// [`Self::push_assign`] whatever is known of `actual`.
    pub(crate) fn assign_now(&mut self, expected: &Type, actual: &Type) {
        let outcome = unify_assignable(&mut self.ctx, expected, actual);
        self.record_unify(outcome);
    }

    /// Check a constructor's `value` against its `field`, recording any failure
    /// as [`Self::push_assign`] does. `written` tells that the constructor's
    /// type arguments are.
    pub(crate) fn push_stored(&mut self, field: &Type, value: &Type, written: bool) {
        // A constructor does not convert what a function in its field takes.
        if !crate::late_slots::holds_function(field) && self.assigned_late(field, value) {
            return;
        }
        let unify = if written {
            crate::unify::unify_written
        } else {
            crate::unify::unify_stored
        };
        let outcome = unify(&mut self.ctx, field, value);
        self.record_unify(outcome);
    }

    /// Settle the field relations whose receiver the statement or function
    /// body just checked has fixed, and anchor every error reported since
    /// `reported` at it, so a field error raised through a generic helper
    /// names where it was written. Implements [TYPE-ERROR-LOCATED].
    pub(crate) fn settle_located(&mut self, reported: usize) {
        self.resolve_field_uses();
        self.locate_errors_since(reported, self.expr_position);
    }

    /// Check a statement appearing inside a block expression, threading new
    /// bindings into the block's local scope. The statement's own position
    /// anchors diagnostics from expressions that carry none of their own.
    pub(crate) fn infer_block_stmt(&mut self, s: &Stmt, env: &mut TypeEnv) {
        let outer = self.expr_position;
        self.expr_position = statement_position(s).or(outer);
        let reported = self.errors.len();
        self.infer_positioned_stmt(s, env);
        self.settle_located(reported);
        self.expr_position = outer;
    }

    fn infer_positioned_stmt(&mut self, s: &Stmt, env: &mut TypeEnv) {
        match s {
            Stmt::Let {
                name,
                mutable,
                ty,
                value,
                position,
                ..
            } => self.check_let(name, *mutable, ty.as_ref(), value, env, *position),
            Stmt::Assignment {
                name,
                value,
                position,
            } => self.check_assignment(name, value, env, *position),
            Stmt::Expr {
                value, position, ..
            } => {
                // A statement is evaluated for its effects and its value is
                // thrown away, so only `Unit` may stand here. Judging that
                // needs the final substitution — a body-local variable can be
                // constrained further down — so the type is banked for
                // [`Checker::validate_discards`]. Implements [BLOCK-DISCARD].
                let inferred = self.infer_expr(value, env);
                self.discards.push(Discard {
                    ty: inferred,
                    position: *position,
                    explicit: false,
                });
            }
            _ => {}
        }
    }
}

/// The position a statement's own source location carries, anchoring
/// diagnostics from expressions that have none of their own.
fn statement_position(s: &Stmt) -> Option<Position> {
    match s {
        Stmt::Let { position, .. }
        | Stmt::Assignment { position, .. }
        | Stmt::Expr { position, .. } => *position,
        _ => None,
    }
}
