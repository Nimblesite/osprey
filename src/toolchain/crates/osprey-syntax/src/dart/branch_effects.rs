//! What a branch, loop or `try` body does to the code around it: which locals
//! declared outside it it writes, and how it can leave
//! ([FLAVOR-DART-IMPERATIVE]).
use super::ast::{DartStmt, DartTry};
use super::imperative::assigned_name;
use std::collections::BTreeSet;

/// The names that belong to the code being scanned.
type Scope = BTreeSet<String>;

#[derive(Default)]
pub(super) struct Effects {
    assigned: BTreeSet<String>,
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

    /// Every outer local written, by assignment or in place.
    pub(super) fn written(&self) -> BTreeSet<String> {
        self.assigned.union(&self.in_place).cloned().collect()
    }

    fn assign(&mut self, name: &str, own: &Scope) {
        if !own.contains(name) {
            let _new = self.assigned.insert(name.to_owned());
        }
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
        if let Some(name) = super::collection_writes::mutated_in_place(stmt)
            && !own.contains(name)
        {
            let _new = self.in_place.insert(name.to_owned());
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
                for name in lp.updates.iter().filter_map(assigned_name) {
                    self.assign(&name, &own);
                }
            }
            _ => {}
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

fn with(own: &Scope, bound: impl IntoIterator<Item = String>) -> Scope {
    let mut own = own.clone();
    own.extend(bound);
    own
}
