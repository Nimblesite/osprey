//! `try`, `catch`, `finally` and `rethrow` over Dart's shared throw effect
//! ([FLAVOR-DART-THROW]). A `throw` performs a `control` operation no handler
//! resumes, so a `try` is a dynamic handler of that effect around its body:
//! the `catch` arm runs in place of the rest of the body, with the thrown
//! value bound. `finally` is an outer handler whose arm runs the cleanup and
//! throws the value on, plus the same cleanup after the joined outcome on
//! every other way out. Body and clauses are joined regions
//! ([FLAVOR-DART-IMPERATIVE]), so locals they assign and `return`, `break`
//! or `continue` inside them leave exactly as in Dart.
use super::ast::{DartCatch, DartExpr, DartStmt, DartTry};
use super::imperative::Shape;
use super::lower::Lowerer;
use super::lower_expr::finish_block;
use super::nullable::{raise_string, THROW_EFFECT};
use osprey_ast::{Expr, HandlerArm, Position, Stage, Stmt};

/// Handler sites, above the uncaught-exception handler's.
const TRY_HANDLER_COLUMN: u32 = 300_000;

/// The binder of a `catch` that names no exception, for `rethrow`.
const CAUGHT: &str = "__dart#caught";

/// The binder of the value a `finally` throws on.
const PENDING: &str = "__dart#pending";

impl Lowerer<'_> {
    /// `t` as its outcome under `shape`; a clause lowering cannot express yet
    /// is reported once, as itself.
    pub(super) fn lower_try(&mut self, t: &DartTry, shape: &Shape) -> Expr {
        self.raises_null_check = true;
        if let Some(problem) = unsupported(t) {
            return self.unlowered(problem, t.pos);
        }
        let body = self.lower_region(&t.body, shape, t.pos);
        let caught = match t.catches.first() {
            Some(clause) => {
                let arm = self.catch_arm(clause, shape, t.pos);
                handler(arm, body, site(t.pos, 0))
            }
            None => body,
        };
        match &t.finally {
            Some(cleanup) => {
                let cleanup = self.lower_region(cleanup, &Shape::default(), t.pos);
                let pending = Expr::Identifier(PENDING.to_owned());
                let rethrown =
                    finish_block(vec![discard(cleanup)], Some(raise_string(pending)), t.pos);
                let arm = arm(PENDING, rethrown);
                handler(arm, caught, site(t.pos, 1))
            }
            None => caught,
        }
    }

    /// The `finally` cleanup on the normal way out, after the join.
    pub(super) fn push_finally(&mut self, t: &DartTry, prefix: &mut Vec<Stmt>) {
        if let Some(cleanup) = &t.finally {
            let cleanup = self.lower_region(cleanup, &Shape::default(), t.pos);
            prefix.push(discard(cleanup));
        }
    }

    fn catch_arm(&mut self, clause: &DartCatch, shape: &Shape, pos: Position) -> HandlerArm {
        let binder = clause
            .exception
            .clone()
            .unwrap_or_else(|| CAUGHT.to_owned());
        let saved = self.bindings.clone();
        // The thrown value is erased: `raise` takes `any`.
        drop(
            self.bindings
                .insert(binder.clone(), Some(erased_object(pos))),
        );
        self.catching.push(binder.clone());
        let body = self.lower_region(&clause.body, shape, pos);
        drop(self.catching.pop());
        self.bindings = saved;
        arm(&binder, body)
    }

    /// `rethrow;`: the innermost `catch`'s exception thrown again.
    pub(super) fn lower_rethrow(&mut self, pos: Position) -> Expr {
        match self.catching.last() {
            Some(binder) => {
                self.raises_null_check = true;
                raise_string(Expr::Identifier(binder.clone()))
            }
            None => self.unlowered("`rethrow` outside a `catch`", pos),
        }
    }
}

/// What this `try` needs that lowering cannot express yet.
fn unsupported(t: &DartTry) -> Option<&'static str> {
    let [clause] = t.catches.as_slice() else {
        return (!t.catches.is_empty())
            .then_some("several `catch` clauses (needs [FLAVOR-DART-RUNTIME-TYPE])");
    };
    if clause.on.as_ref().is_some_and(|ty| !catches_everything(ty)) {
        return Some("`on` clauses that test the thrown type (needs [FLAVOR-DART-RUNTIME-TYPE])");
    }
    if clause
        .stack
        .as_ref()
        .is_some_and(|stack| super::fresh_cascade::reads_name(&clause.body, stack))
    {
        return Some("`catch` stack traces");
    }
    None
}

fn erased_object(pos: Position) -> super::ast::DartType {
    super::ast::DartType::Named {
        name: "Object".to_owned(),
        args: Vec::new(),
        pos,
    }
}

fn catches_everything(ty: &super::ast::DartType) -> bool {
    matches!(ty, super::ast::DartType::Named { name, args, .. }
        if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic"))
}

/// Whether every path through `stmts` returns or throws, by Dart's own
/// definite-completion rules, so code after them is unreachable.
pub(super) fn always_exits(stmts: &[DartStmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        DartStmt::Return(..) | DartStmt::Rethrow(_) | DartStmt::Expr(DartExpr::Throw(_), _) => true,
        DartStmt::Block(inner, _) => always_exits(inner),
        DartStmt::If {
            then_branch,
            else_branch: Some(otherwise),
            ..
        } => always_exits(then_branch) && always_exits(otherwise),
        DartStmt::Try(t) => {
            t.finally.as_deref().is_some_and(always_exits)
                || (always_exits(&t.body) && t.catches.iter().all(|c| always_exits(&c.body)))
        }
        _ => false,
    })
}

fn handler(arm: HandlerArm, body: Expr, position: Position) -> Expr {
    Expr::Handler {
        stage: Stage::Dynamic,
        effect: THROW_EFFECT.to_owned(),
        arms: vec![arm],
        return_clause: None,
        finally: None,
        body: Box::new(body),
        position: Some(position),
    }
}

fn arm(binder: &str, body: Expr) -> HandlerArm {
    HandlerArm {
        operation: "raise".to_owned(),
        params: vec![binder.to_owned()],
        body,
        position: None,
    }
}

fn discard(value: Expr) -> Stmt {
    Stmt::Expr {
        value,
        doc: None,
        position: None,
    }
}

/// A handler site unique to this `try` and `slot` (its catch or finally).
fn site(pos: Position, slot: u32) -> Position {
    Position {
        line: pos.line,
        column: TRY_HANDLER_COLUMN
            .saturating_add(pos.column.saturating_mul(2))
            .saturating_add(slot),
    }
}
