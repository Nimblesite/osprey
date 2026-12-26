//! `finally` ([FLAVOR-DART-THROW]): an outer handler whose arm runs the
//! cleanup and throws the value on, and the same cleanup after the joined
//! outcome on every other way out. A cleanup that itself returns, breaks or
//! continues wins over how the `try` was left: its own outcome replaces the
//! `try`'s, a thrown value included.
use super::ast::{DartStmt, DartTry};
use super::imperative::{field, let_stmt, Flow, Shape, FLOW, JOIN, RET};
use super::lower::Lowerer;
use super::lower_expr::finish_block;
use super::lower_forms::positional_call;
use super::nullable::raise_string;
use super::try_lower::discard;
use osprey_ast::{Expr, FieldAssignment, MatchArm, Pattern, Position, Stmt};

/// The binder of the value a `finally` throws on.
pub(super) const PENDING: &str = "__dart#pending";

/// The outcome of a `finally`.
const CLEANED: &str = "$cleaned";

impl Lowerer<'_> {
    /// Whether `cleanup` can leave other than by falling through.
    pub(super) fn exits(&self, cleanup: &[DartStmt]) -> bool {
        self.branch_shape(&[cleanup]).flow
    }

    /// What a `finally` does with the value a `throw` left: the cleanup, then
    /// the value thrown on, unless the cleanup exits. Then the outcome says
    /// how, negated: the cleanup already ran.
    pub(super) fn thrown_through(
        &mut self,
        cleanup: &[DartStmt],
        shape: Option<&Shape>,
        pos: Position,
    ) -> Expr {
        let onward = raise_string(Expr::Identifier(PENDING.to_owned()));
        let saved = self.bindings.clone();
        let mut stmts = Vec::new();
        self.catch_up(&[], pos, &mut stmts);
        let shape = shape.filter(|_| self.exits(cleanup));
        let cleaned = self.lower_region(cleanup, shape.unwrap_or(&Shape::default()), pos);
        self.bindings = saved;
        let Some(shape) = shape else {
            stmts.push(discard(cleaned));
            return finish_block(stmts, Some(onward), pos);
        };
        let exit = negated(field(CLEANED, FLOW));
        let left = fell_through(onward, outcome_of(shape, CLEANED, exit, CLEANED));
        stmts.push(self.join_let(CLEANED, cleaned, pos));
        finish_block(stmts, Some(left), pos)
    }

    /// The cleanup on every other way out, after the join and the locals it
    /// carries, some of which the cleanup may write again.
    pub(super) fn push_finally(&mut self, t: &DartTry, shape: &Shape, prefix: &mut Vec<Stmt>) {
        let Some(cleanup) = &t.finally else {
            return;
        };
        if self.exits(cleanup) {
            return self.push_exiting_finally(cleanup, shape, prefix, t.pos);
        }
        let shape = self.branch_shape(&[cleanup]);
        let outcome = self.lower_region(cleanup, &shape, t.pos);
        if shape.carried.is_empty() {
            prefix.push(discard(outcome));
            return;
        }
        prefix.push(self.join_let(CLEANED, outcome, t.pos));
        rebind(&shape, CLEANED, prefix);
    }

    fn push_exiting_finally(
        &mut self,
        cleanup: &[DartStmt],
        shape: &Shape,
        prefix: &mut Vec<Stmt>,
        pos: Position,
    ) {
        let cleaned = self.lower_region(cleanup, shape, pos);
        let already = Expr::Binary {
            op: "<".to_owned(),
            left: Box::new(field(JOIN, FLOW)),
            right: Box::new(Flow::Normal.code()),
            position: Some(self.next_synth_pos(pos)),
        };
        let ran = outcome_of(shape, JOIN, negated(field(JOIN, FLOW)), JOIN);
        let cleaned = crate::desugar::bool_match(already, ran, cleaned);
        prefix.push(self.join_let(CLEANED, cleaned, pos));
        let kept = outcome_of(shape, CLEANED, field(JOIN, FLOW), JOIN);
        let left = fell_through(kept, Expr::Identifier(CLEANED.to_owned()));
        prefix.push(self.join_let(JOIN, left, pos));
        rebind(shape, JOIN, prefix);
    }
}

/// The locals `shape` carries, bound anew from the outcome `record`.
pub(super) fn rebind(shape: &Shape, record: &str, prefix: &mut Vec<Stmt>) {
    let locals = shape.carried.iter();
    prefix.extend(locals.map(|name| let_stmt(name, field(record, name))));
}

/// `normal` when the cleanup fell through, else `exited`.
fn fell_through(normal: Expr, exited: Expr) -> Expr {
    Expr::Match {
        value: Box::new(field(CLEANED, FLOW)),
        arms: vec![
            MatchArm {
                pattern: Pattern::Literal(Box::new(Flow::Normal.code())),
                body: normal,
            },
            MatchArm {
                pattern: Pattern::Wildcard,
                body: exited,
            },
        ],
    }
}

/// An outcome of `shape` with the locals of `record`, left by `flow` with
/// what `returned` returns.
fn outcome_of(shape: &Shape, record: &str, flow: Expr, returned: &str) -> Expr {
    let assignment = |name: &str, value| FieldAssignment {
        name: name.to_owned(),
        value,
    };
    let locals = shape.carried.iter();
    let mut fields: Vec<_> = locals
        .map(|name| assignment(name, field(record, name)))
        .collect();
    fields.push(assignment(FLOW, flow));
    if shape.ret {
        fields.push(assignment(RET, field(returned, RET)));
    }
    Expr::Object(fields)
}

fn negated(flow: Expr) -> Expr {
    positional_call("wrapSub", vec![Expr::Integer(0), flow])
}
