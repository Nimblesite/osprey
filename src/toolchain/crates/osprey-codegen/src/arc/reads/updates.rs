//! The reads of a record update, and of the `match` subject before one
//! [MEM-REUSE-WHEN].
use super::Reads;
use osprey_ast::freevars::pattern_bindings;
use osprey_ast::{Expr, FieldAssignment, MatchArm};

/// Whether no arm binds a name: nothing of the subject outlives the choice.
fn binds_nothing(arms: &[MatchArm]) -> bool {
    let binds = |arm: &MatchArm| pattern_bindings(&arm.pattern);
    arms.iter().all(|arm| binds(arm).is_empty())
}

impl Reads<'_> {
    /// An updated copy reads each new field, then its base once: where blocks
    /// are reused, a read of the base inside a new field comes before the
    /// update takes it and is no second read.
    pub(super) fn update(&mut self, record: &str, fields: &[FieldAssignment]) {
        let reuses = self.cg.is_some_and(super::super::reuses);
        self.updating.extend(reuses.then(|| record.to_owned()));
        self.visit_in_any_order(fields.iter().map(|field| &field.value));
        self.updating
            .truncate(self.updating.len() - usize::from(reuses));
        self.add(record, 1);
    }

    /// Whether a field read out of `root` here is over before anything takes
    /// `root`: in a new field value of an update of `root`, or in a `match`
    /// subject with nothing having read `root` whole before it. A later whole
    /// read in that subject counts this one after all ([`Self::add`]).
    pub(super) fn ends_first(&mut self, root: &str) -> bool {
        if self.updating.iter().any(|base| base == root) {
            return true;
        }
        let early = self.early && !self.whole.contains(root);
        for reads in [&mut self.waiting, &mut self.uncounted] {
            reads.extend(early.then(|| root.to_owned()));
        }
        early
    }

    /// The value a `match` chooses by.
    pub(super) fn subject(&mut self, value: &Expr, arms: &[MatchArm]) {
        let early = self.cg.is_some_and(super::super::reuses) && binds_nothing(arms);
        let outer = std::mem::replace(&mut self.early, early);
        let waiting = self.waiting.clone();
        self.before_insert(value, arms.iter().map(|arm| &arm.body));
        self.early = outer;
        self.waiting = waiting;
    }

    /// Values that run in the order their fields or parameters are declared,
    /// not in the order written here: a subject that ended in one of them may
    /// still run after another has taken the record it reads.
    pub(super) fn visit_in_any_order<'a>(&mut self, values: impl Iterator<Item = &'a Expr>) {
        let waiting = self.waiting.clone();
        let mut uncounted = std::mem::take(&mut self.uncounted);
        for value in values {
            self.visit(value);
            self.waiting.extend(self.uncounted.iter().cloned());
        }
        self.uncounted.append(&mut uncounted);
        self.waiting = waiting;
    }
}
