//! What a statement runs ahead of itself ([FLAVOR-DART-IMPERATIVE]). A plain
//! local is a binding, so an assignment inside an expression (`xs[i++] = 9`)
//! binds the local anew before the statement. The rest of the expression keeps
//! Dart's order around it: a read that comes first sees the value from before
//! the assignment, and code that only sometimes runs assigns only when it does
//! (`chosen`).
use super::ast::{DartExpr, DartStmt, DartType};
use super::branch_effects::own_values;
use super::lower::Lowerer;
use super::lower_forms::let_stmt;
use super::nullable::some_expr;
use osprey_ast::{Expr, Position, Stmt};
use std::collections::BTreeSet;

#[derive(Debug, Default)]
pub(super) struct Pending {
    stmts: Vec<Stmt>,
    /// The locals the statement's own expressions assign.
    assigned: BTreeSet<String>,
    /// Those of them assigned more than once.
    again: BTreeSet<String>,
    /// Whether branches or a body follow. They carry a `T?` local out as `T?`,
    /// so assigning it here must not narrow it to `T`.
    header: bool,
    /// Where the statement is.
    at: Position,
}

impl Lowerer<'_> {
    /// Starts collecting what `stmt` runs ahead of itself. Returns what the
    /// statement around it collected.
    pub(super) fn open_pending_of(&mut self, stmt: &DartStmt) -> Option<Pending> {
        let header = matches!(stmt, DartStmt::If { .. } | DartStmt::Switch { .. });
        let outer = self.open_pending(own_values(stmt), header);
        if let (Some(here), Some(at)) = (&mut self.pending, place_of(stmt)) {
            here.at = at;
        }
        outer
    }

    /// [`Self::open_pending_of`] for `values`, the header of a statement.
    pub(super) fn open_header<'e>(
        &mut self,
        values: impl IntoIterator<Item = &'e DartExpr>,
    ) -> Option<Pending> {
        self.open_pending(values, true)
    }

    fn open_pending<'e>(
        &mut self,
        values: impl IntoIterator<Item = &'e DartExpr>,
        header: bool,
    ) -> Option<Pending> {
        let (assigned, again) = self.written_in(values);
        self.pending.replace(Pending {
            stmts: Vec::new(),
            assigned,
            again,
            header,
            at: self.statement_position(),
        })
    }

    /// Ends what [`Self::open_pending_of`] started: what to run first, in order.
    pub(super) fn close_pending(&mut self, outer: Option<Pending>) -> Vec<Stmt> {
        std::mem::replace(&mut self.pending, outer)
            .unwrap_or_default()
            .stmts
    }

    /// [`Self::close_pending`] into `prefix`, ahead of what the statement
    /// itself pushed from `start` on.
    pub(super) fn flush_pending(
        &mut self,
        outer: Option<Pending>,
        prefix: &mut Vec<Stmt>,
        start: usize,
    ) {
        let at = start.min(prefix.len());
        drop(prefix.splice(at..at, self.close_pending(outer)));
    }

    /// Where the statement being lowered is, as far as the source says.
    pub(super) fn statement_position(&self) -> Position {
        let here = self.pending.as_ref().map(|here| here.at);
        here.unwrap_or_default()
    }

    pub(super) fn run_first(&mut self, stmt: Stmt) {
        self.pending.get_or_insert_default().stmts.push(stmt);
    }

    /// Runs in `out` what was collected so far, ahead of what comes there next.
    pub(super) fn first_into(&mut self, out: &mut Vec<Stmt>) {
        if let Some(here) = &mut self.pending {
            out.append(&mut here.stmts);
        }
    }

    /// Whether an expression here can assign the plain local `name`.
    pub(super) fn assigns_here(&self, name: &str) -> bool {
        self.pending.is_some() && self.bindings.contains_key(name)
    }

    /// Whether an expression here assigns a plain local.
    pub(super) fn assigns_somewhere(&self) -> bool {
        let here = self.pending.as_ref();
        here.is_some_and(|here| !here.assigned.is_empty())
    }

    /// `value` under a name of its own, bound ahead of the statement.
    pub(super) fn seen_first(&mut self, value: Expr, pos: Position) -> Expr {
        let site = self.next_synth_pos(pos);
        let name = format!("__dart#seen_{}", self.synth_seq);
        self.run_first(let_stmt(&name, value, Some(site)));
        Expr::Identifier(name)
    }

    /// The value of the plain local `name`, taken before a later assignment in
    /// the same statement can change it: `xs[i] = i++`.
    pub(super) fn read_in_order(&mut self, name: &str) -> Expr {
        let read = self.checked_read(name, Expr::Identifier(name.to_owned()));
        let assigned = self.pending.as_ref().map(|here| &here.assigned);
        if assigned.is_some_and(|assigned| assigned.contains(name)) {
            return self.seen_first(read, Position::default());
        }
        read
    }

    /// `name op= value` ahead of the statement around it, and its value there.
    pub(super) fn assign_first(
        &mut self,
        name: &str,
        op: Option<&str>,
        value: &DartExpr,
        postfix: bool,
        pos: Position,
    ) -> Expr {
        let own = Expr::Identifier(name.to_owned());
        let before = postfix.then(|| self.seen_first(own.clone(), pos));
        let was = self.bindings.get(name).cloned().flatten();
        let mut ran = Vec::new();
        let _ends = self.lower_assign_stmt(name, op, value, pos, &mut ran);
        for stmt in ran {
            self.run_first(stmt);
        }
        let header = self.pending.as_ref().is_some_and(|here| here.header);
        let nullable = |ty: Option<&DartType>| matches!(ty, Some(DartType::Nullable(_)));
        let now = self.bindings.get(name).and_then(Option::as_ref);
        if !header || !nullable(was.as_ref()) || nullable(now) {
            return before.unwrap_or_else(|| self.assigned_value_of(name, pos));
        }
        let narrowed = self.seen_first(own, pos);
        let site = self.next_synth_pos(pos);
        self.run_first(let_stmt(name, some_expr(narrowed.clone()), Some(site)));
        drop(self.bindings.insert(name.to_owned(), was));
        before.unwrap_or(narrowed)
    }

    /// What `name = value` answers: the local itself, unless the statement
    /// assigns it again, as `f(--a, --a)` does.
    fn assigned_value_of(&mut self, name: &str, pos: Position) -> Expr {
        let own = Expr::Identifier(name.to_owned());
        let here = self.pending.as_ref();
        if here.is_some_and(|here| here.again.contains(name)) {
            return self.seen_first(own, pos);
        }
        own
    }

    /// The plain local `name` as `name op= value` reads it: before `value`,
    /// which may assign it too.
    pub(super) fn old_value(&mut self, name: &str, value: &DartExpr) -> Expr {
        if self.assigned_in([value]).contains(name) {
            return self.read_in_order(name);
        }
        self.checked_read(name, Expr::Identifier(name.to_owned()))
    }

    /// A statement that only runs ahead of something else, bound in `out`.
    pub(super) fn lower_header_stmt(
        &mut self,
        stmt: &DartStmt,
        (ends, pos): (&'static str, Position),
        out: &mut Vec<Stmt>,
    ) {
        let start = out.len();
        let outer = self.open_header(own_values(stmt));
        let done = self.lower_one_stmt(stmt, false, &[], out);
        self.flush_pending(outer, out, start);
        if done.is_some() {
            drop(self.unlowered(ends, pos));
        }
    }
}

fn place_of(stmt: &DartStmt) -> Option<Position> {
    let values = own_values(stmt).into_iter();
    let mut near = values.map(super::operand_order::position_of);
    super::alias_flow::position_of(stmt).or_else(|| near.find(|pos| *pos != Position::default()))
}
