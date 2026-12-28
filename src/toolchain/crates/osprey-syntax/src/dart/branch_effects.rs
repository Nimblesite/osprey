//! What a branch, loop or `try` body does to the code around it: which locals
//! declared outside it it writes, and how it can leave
//! ([FLAVOR-DART-IMPERATIVE]).
use super::ast::{DartExpr, DartLoop, DartStmt, DartTry};
use super::collection_writes::written_places;
use super::imperative::assigned_name;
use std::collections::BTreeSet;

/// The names that belong to the code being scanned.
type Scope = BTreeSet<String>;

#[derive(Default)]
pub(super) struct Effects {
    assigned: BTreeSet<String>,
    /// Locals written more than once.
    again: BTreeSet<String>,
    /// Locals written in place (`xs.add(e)`, `xs[i] = v`): a region carries
    /// them out, but they keep a Dart type promotion (#730).
    in_place: BTreeSet<String>,
    pub(super) ret: bool,
    pub(super) jump: bool,
}

/// Whether `stmts` assign the local `name` anywhere, nested blocks included.
pub(super) fn assigns(stmts: &[DartStmt], name: &str) -> bool {
    Effects::of(&[stmts]).assigned.contains(name)
}

/// The names `values` give another value.
pub(super) fn rebound_in<'e>(values: impl IntoIterator<Item = &'e DartExpr>) -> BTreeSet<String> {
    Effects::of_values(values).assigned
}

/// The locals `stmts` themselves declare, which their whole block sees.
pub(super) fn declared_by(stmts: &[DartStmt]) -> BTreeSet<String> {
    let vars = stmts.iter().filter_map(|stmt| match stmt {
        DartStmt::Vars(vars) => Some(vars),
        _ => None,
    });
    vars.flatten().map(|var| var.name.clone()).collect()
}

impl Effects {
    pub(super) fn of(branches: &[&[DartStmt]]) -> Self {
        let mut effects = Self::default();
        for branch in branches {
            effects.block(branch, &Scope::new(), false);
        }
        effects
    }

    /// What one turn of the loop `lp` does, its jumps included.
    pub(super) fn of_turn(lp: &DartLoop) -> Self {
        let mut effects = Self::of(&[&lp.body]);
        effects.header(lp, &Scope::new());
        // What `init` assigns leaves with the loop's own outcome.
        effects.block(&lp.init, &Scope::new(), true);
        effects
    }

    fn of_values<'e>(values: impl IntoIterator<Item = &'e DartExpr>) -> Self {
        let mut effects = Self::default();
        for value in values {
            effects.value(value, &Scope::new());
        }
        effects
    }

    /// Every outer local written, by assignment or in place.
    pub(super) fn written(&self) -> BTreeSet<String> {
        self.assigned.union(&self.in_place).cloned().collect()
    }

    fn assign(&mut self, name: &str, own: &Scope) {
        if !own.contains(name) && !self.assigned.insert(name.to_owned()) {
            let _new = self.again.insert(name.to_owned());
        }
    }

    fn in_place(&mut self, collection: Option<&DartExpr>, own: &Scope) {
        let places = collection.into_iter().flat_map(written_places);
        let names = places.filter_map(super::collection_writes::named);
        self.in_place
            .extend(names.filter(|name| !own.contains(*name)).map(str::to_owned));
    }

    /// `in_loop` marks statements inside a nested loop, whose jumps stay there.
    fn block(&mut self, stmts: &[DartStmt], outer: &Scope, in_loop: bool) {
        let mut own = outer.clone();
        own.extend(declared_by(stmts));
        for stmt in stmts {
            self.statement(stmt, &own, in_loop);
        }
    }

    fn statement(&mut self, stmt: &DartStmt, own: &Scope, in_loop: bool) {
        if let DartStmt::MemberAssign { target, .. } = stmt {
            self.in_place(super::collection_writes::written_inside(target), own);
        }
        for value in own_values(stmt) {
            self.value(value, own);
        }
        match stmt {
            DartStmt::Assign { name, .. } => self.assign(name, own),
            DartStmt::Return(..) => self.ret = true,
            DartStmt::Break(_) | DartStmt::Continue(_) => self.jump |= !in_loop,
            DartStmt::If {
                then_branch,
                else_branch,
                ..
            } => {
                self.block(then_branch, own, in_loop);
                self.block(else_branch.as_deref().unwrap_or(&[]), own, in_loop);
            }
            DartStmt::Block(inner, _) => self.block(inner, own, in_loop),
            DartStmt::Switch { cases, .. } => {
                for case in cases {
                    let mut own = own.clone();
                    super::static_cells::collect_pattern_names(&case.pattern, &mut own);
                    self.block(&case.body, &own, in_loop);
                }
            }
            DartStmt::ForIn(each) => {
                let bound = std::iter::once(&each.variable).chain(each.index.as_deref());
                let own = with(own, bound.map(|param| param.name.clone()));
                self.block(&each.body, &own, true);
            }
            DartStmt::Try(t) => self.try_block(t, own, in_loop),
            DartStmt::Loop(lp) => {
                self.block(&lp.init, own, true);
                let own = with(own, declared_by(&lp.init));
                self.block(&lp.body, &own, true);
                self.header(lp, &own);
            }
            _ => {}
        }
    }

    /// What the test and the updates of `lp` assign.
    fn header(&mut self, lp: &DartLoop, own: &Scope) {
        for value in lp.condition.iter().chain(&lp.updates) {
            self.value(value, own);
        }
    }

    /// An assignment inside an expression, such as `xs[i++] = 9`. A closure's
    /// own writes are cells, so none is looked for in one.
    fn value(&mut self, expr: &DartExpr, own: &Scope) {
        self.in_place(super::collection_writes::written_by(expr), own);
        if let Some(name) = assigned_name(expr) {
            self.assign(&name, own);
        }
        if let DartExpr::SwitchExpr {
            scrutinee, arms, ..
        } = expr
        {
            self.value(scrutinee, own);
            for arm in arms {
                let mut own = own.clone();
                super::static_cells::collect_pattern_names(&arm.pattern, &mut own);
                for value in arm.guard.iter().chain([&arm.body]) {
                    self.value(value, &own);
                }
            }
            return;
        }
        let bound = names_bound_in(expr);
        let own = if bound.is_empty() {
            own
        } else {
            &with(own, bound)
        };
        for child in super::local_slots::direct_children(expr) {
            self.value(child, own);
        }
    }

    fn try_block(&mut self, t: &DartTry, own: &Scope, in_loop: bool) {
        self.block(&t.body, own, in_loop);
        for clause in &t.catches {
            let bound = clause.exception.iter().chain(&clause.stack).cloned();
            self.block(&clause.body, &with(own, bound), in_loop);
        }
        self.block(t.finally.as_deref().unwrap_or(&[]), own, in_loop);
    }
}

impl super::lower::Lowerer<'_> {
    /// The locals `values` assign, or hold a collection `values` write.
    pub(super) fn assigned_in<'e>(
        &self,
        values: impl IntoIterator<Item = &'e DartExpr>,
    ) -> BTreeSet<String> {
        self.written_in(values).0
    }

    /// [`Self::assigned_in`], and those of them assigned more than once.
    pub(super) fn written_in<'e>(
        &self,
        values: impl IntoIterator<Item = &'e DartExpr>,
    ) -> (BTreeSet<String>, BTreeSet<String>) {
        let Effects {
            mut assigned,
            again,
            in_place,
            ..
        } = Effects::of_values(values);
        assigned.extend(
            in_place
                .into_iter()
                .filter(|name| self.holds_collection(name)),
        );
        (assigned, again)
    }

    /// Whether the plain local `name` holds a collection, as far as is known.
    pub(super) fn holds_collection(&self, name: &str) -> bool {
        match self.bindings.get(name) {
            Some(Some(ty)) => super::collection_ops::Kind::of(ty).is_some(),
            Some(None) => true,
            None => false,
        }
    }
}

/// The expressions `stmt` itself evaluates, outside the statements in it.
pub(super) fn own_values(stmt: &DartStmt) -> Vec<&DartExpr> {
    match stmt {
        DartStmt::Vars(vars) => vars.iter().filter_map(|var| var.init.as_ref()).collect(),
        DartStmt::ForIn(each) => vec![&each.iterable],
        DartStmt::Assert {
            condition, message, ..
        } => std::iter::once(condition).chain(message).collect(),
        DartStmt::Return(value, _) => value.iter().collect(),
        DartStmt::If { cond, .. } => vec![cond],
        DartStmt::Switch { scrutinee, .. } => vec![scrutinee],
        DartStmt::Assign { value, .. } | DartStmt::Expr(value, _) => vec![value],
        DartStmt::MemberAssign { target, value, .. } => vec![target, value],
        _ => Vec::new(),
    }
}

/// The names a `?.` or a collection `for` binds for its parts.
fn names_bound_in(expr: &DartExpr) -> Scope {
    let mut names = Scope::new();
    match expr {
        DartExpr::NullAware { binder, .. } => names.extend([binder.clone()]),
        DartExpr::CollectionFor { variable, .. } => names.extend([variable.name.clone()]),
        DartExpr::CollectionForLoop { parts, .. } => {
            let init = parts.init.as_deref().map(std::slice::from_ref);
            names.extend(declared_by(init.unwrap_or_default()));
        }
        _ => {}
    }
    names
}

fn with(own: &Scope, bound: impl IntoIterator<Item = String>) -> Scope {
    let mut own = own.clone();
    own.extend(bound);
    own
}
