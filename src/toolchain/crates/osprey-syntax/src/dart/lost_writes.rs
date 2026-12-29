//! What a `throw` would lose without a word ([FLAVOR-DART-THROW]). Most locals a
//! `try` writes live in a cell, which a `throw` leaves alone (`try_cells`). One
//! that holds functions, or whose type is not known, stays a plain binding, and
//! a `throw` takes it back to its value from before the `try`. So a `try` that
//! can throw after such a write, with code behind it that reads the local, is
//! refused (#896).
use super::alias_scan::{Point, Scan};
use super::ast::{DartExpr, DartFnBody, DartStmt, DartTry, DartType};
use super::branch_effects::{declared_by, own_values, Effects};
use super::collection_ops::Kind;
use super::local_slots::direct_children;
use super::lower::Lowerer;
use super::static_cells::mentions;
use std::collections::BTreeSet;

/// Members of Dart's own values that throw for some receiver or argument.
const THROWS: [&str; 34] = [
    "ceil",
    "clamp",
    "codeUnitAt",
    "elementAt",
    "fillRange",
    "first",
    "firstWhere",
    "floor",
    "getRange",
    "insert",
    "insertAll",
    "last",
    "lastWhere",
    "reduce",
    "remainder",
    "removeAt",
    "removeLast",
    "removeRange",
    "replaceRange",
    "setAll",
    "setRange",
    "single",
    "singleWhere",
    "skip",
    "sublist",
    "substring",
    "take",
    "toInt",
    "toRadixString",
    "toStringAsFixed",
    "toStringAsPrecision",
    "truncate",
    "round",
    "update",
];

impl Scan<'_> {
    /// Notes the locals `t` writes that something may read once `t` has thrown.
    /// `caught` says whether code behind `t` runs then.
    pub(super) fn note_read_after(&mut self, t: &DartTry, caught: bool, at: &Point) {
        let written = Effects::of(&regions(t)).written().into_iter();
        let read = written.filter(|name| {
            let clauses = t.catches.iter().map(|clause| &clause.body);
            let mut handlers = clauses.chain(&t.finally);
            handlers.any(|stmts| mentions(stmts, name)) || (caught && self.used_later(name, at))
        });
        let read: BTreeSet<_> = read.collect();
        if let Some(refused) = self.refusals().filter(|_| !read.is_empty()) {
            let place = (t.pos.line, t.pos.column);
            refused.read_after.entry(place).or_default().extend(read);
        }
    }
}

/// The code of `t` that something else of `t` runs after: its body and, before
/// a `finally`, its clauses.
pub(super) fn regions(t: &DartTry) -> Vec<&[DartStmt]> {
    let clauses = t.catches.iter().filter(|_| t.finally.is_some());
    std::iter::once(t.body.as_slice())
        .chain(clauses.map(|clause| clause.body.as_slice()))
        .collect()
}

/// How far a walk through a `try` has come for one local.
#[derive(Clone, Copy, Default)]
struct Walk {
    written: bool,
    /// Whether something after a write can throw.
    lost: bool,
}

impl Walk {
    fn or(self, other: Self) -> Self {
        Self {
            written: self.written || other.written,
            lost: self.lost || other.lost,
        }
    }
}

impl Lowerer<'_> {
    /// Refuses `t` when a `throw` in it loses a write that is read later.
    /// `kept` are the locals whose last value survives one.
    pub(super) fn refuse_lost_writes(&mut self, t: &DartTry, kept: &[(String, DartType)]) {
        let read = self.unseen.read_after.get(&(t.pos.line, t.pos.column));
        let read = read.cloned().unwrap_or_default();
        for name in &read {
            let plain =
                self.bindings.contains_key(name) && !kept.iter().any(|(known, _)| known == name);
            if plain
                && regions(t)
                    .into_iter()
                    .any(|region| self.loses(region, name))
            {
                let message = format!(
                    "a `throw` in this `try` would lose the change it makes to `{name}`, which \
                     Dart keeps. Change `{name}` before or after the `try`, or after the last \
                     call in it that can throw"
                );
                drop(self.refuse(&message, t.pos));
            }
        }
    }

    fn loses(&self, region: &[DartStmt], name: &str) -> bool {
        self.walked(region, name, Walk::default()).lost
    }

    fn walked(&self, stmts: &[DartStmt], name: &str, start: Walk) -> Walk {
        if declared_by(stmts).contains(name) {
            return start;
        }
        stmts
            .iter()
            .fold(start, |at, stmt| self.walked_stmt(stmt, name, at))
    }

    fn walked_stmt(&self, stmt: &DartStmt, name: &str, mut at: Walk) -> Walk {
        let throws = matches!(stmt, DartStmt::Rethrow(_))
            || own_values(stmt)
                .into_iter()
                .any(|value| self.may_throw(value));
        at.lost |= at.written && throws;
        let each = |stmts: &[DartStmt], at: Walk| self.walked(stmts, name, at);
        let turns = |stmts: &[DartStmt]| each(stmts, each(stmts, at)).or(at);
        match stmt {
            DartStmt::Block(inner, _) => each(inner, at),
            DartStmt::If {
                then_branch,
                else_branch,
                ..
            } => each(then_branch, at).or(each(else_branch.as_deref().unwrap_or(&[]), at)),
            DartStmt::Switch { cases, .. } => {
                let cases = cases.iter().map(|case| each(&case.body, at));
                cases.fold(at, Walk::or)
            }
            DartStmt::ForIn(lp) => turns(&lp.body),
            DartStmt::Loop(lp) => turns(&lp.body),
            DartStmt::Try(t) => {
                let body = each(&t.body, at);
                let clauses = t.catches.iter().map(|clause| each(&clause.body, body));
                let caught = clauses.fold(body, Walk::or);
                each(t.finally.as_deref().unwrap_or(&[]), caught)
            }
            _ => {
                let writes = Effects::of(&[std::slice::from_ref(stmt)]);
                at.written |= writes.written().contains(name);
                at
            }
        }
    }

    /// Whether running `expr` can throw, as far as its types tell.
    fn may_throw(&self, expr: &DartExpr) -> bool {
        let itself = match expr {
            DartExpr::Throw(_) | DartExpr::NullCheck(..) | DartExpr::Cast { .. } => true,
            DartExpr::Index { target, .. } => self.core_kind(target) != Some(Kind::Map),
            DartExpr::Binary { op, right, .. } => operator_may_throw(op, right),
            DartExpr::Lambda { body, .. } => return self.body_may_throw(body),
            DartExpr::Cascade { .. } => return self.cascade_may_throw(expr),
            DartExpr::Field { target, field } if self.is_core(target) => {
                THROWS.contains(&field.as_str())
            }
            DartExpr::Field { field, .. } => self.is_getter(field),
            DartExpr::Call { callee, .. } => self.call_may_throw(expr, callee),
            _ => false,
        };
        itself
            || self.implies_acts(expr)
            || direct_children(expr)
                .into_iter()
                .any(|child| self.may_throw(child))
    }

    /// `xs..add(a)..add(b)` on one of Dart's own values, or another cascade.
    fn cascade_may_throw(&self, expr: &DartExpr) -> bool {
        let (receiver, sections) = super::lower_forms::cascade_steps(expr);
        let core = self.is_core(receiver);
        let throws = |section: &DartExpr| match section {
            DartExpr::Call { callee, args, .. } if core => {
                !matches!(callee.as_ref(), DartExpr::Field { field, .. }
                    if !THROWS.contains(&field.as_str()))
                    || args.iter().any(|arg| self.may_throw(&arg.value))
            }
            _ => true,
        };
        self.may_throw(receiver) || sections.into_iter().any(|(section, _)| throws(section))
    }

    fn call_may_throw(&self, call: &DartExpr, callee: &DartExpr) -> bool {
        match callee {
            DartExpr::Ident(name) if name == "print" => false,
            DartExpr::Field { target, .. } if self.is_core(target) => false,
            _ => self.calls(call),
        }
    }

    fn body_may_throw(&self, body: &DartFnBody) -> bool {
        match body {
            DartFnBody::Expr(value) => self.may_throw(value),
            // Followed as if a write came first.
            DartFnBody::Block(stmts, _) => {
                let written = Walk {
                    written: true,
                    lost: false,
                };
                self.walked(stmts, "", written).lost
            }
        }
    }

    fn core_kind(&self, expr: &DartExpr) -> Option<Kind> {
        Kind::of(self.expression_type_hint(expr)?.non_nullable())
    }

    /// Whether `expr` is one of Dart's own values, whose members run no code of
    /// the program but what they are given.
    pub(super) fn is_core(&self, expr: &DartExpr) -> bool {
        let ty = self.expression_type_hint(expr);
        ty.is_some_and(|ty| super::operand_order::is_core_value(ty.non_nullable()))
    }

    /// Whether some class of the project answers `name` with a getter.
    fn is_getter(&self, name: &str) -> bool {
        self.project.is_some_and(|project| {
            let mut methods = project
                .classes
                .values()
                .flat_map(|(_, class)| &class.methods);
            methods.any(|method| method.is_getter && method.name == name)
        })
    }
}

/// The locals read after each `try`, by its line and column.
pub(super) type ReadAfter = std::collections::BTreeMap<(u32, u32), BTreeSet<String>>;

/// Whether `op` can throw for what stands on its right: a division by zero, or
/// a shift by a negative number.
fn operator_may_throw(op: &str, right: &DartExpr) -> bool {
    match (op, right) {
        ("~/" | "%", DartExpr::Int(by)) => *by == 0,
        ("<<" | ">>" | ">>>", DartExpr::Int(by)) => *by < 0,
        _ => matches!(op, "~/" | "%" | "<<" | ">>" | ">>>"),
    }
}
