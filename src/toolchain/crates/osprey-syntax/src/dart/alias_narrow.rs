//! Scoped `is` / `is!` type narrowing for the Dart collection-alias scan
//! ([FLAVOR-DART-COLLECTION-ALIASES], #973). Keyed by declaration address so
//! inner bindings, closures, catch clauses, switch patterns, and reassigned
//! variables never inherit an outer variable's narrowed type.
use super::alias_frames::Declared;
use super::alias_project::Code;
use super::alias_scan::Scan;
use super::alias_types::Value;
use super::ast::{DartExpr, DartStmt, DartType};

/// Narrowed entries saved before entering a branch, guard, or shadowing scope.
pub(super) type SavedNarrow = Vec<(usize, Option<DartType>)>;

impl Scan<'_> {
    /// Narrowed type of `declared`, if still active for that exact declaration.
    pub(super) fn narrowed_type(&self, declared: Declared<'_>) -> Option<DartType> {
        declared
            .id()
            .and_then(|id| self.since.narrowed.get(&id).cloned())
    }

    /// Permanently drops narrowing for `name`'s declaration after a reassignment.
    pub(super) fn demote_narrowed(&mut self, name: &str) {
        if let Some(id) = self.declaration(name).and_then(Declared::id) {
            let _new = self.since.demoted.insert(id);
            let _prev = self.since.narrowed.remove(&id);
        }
    }

    /// Runs `run` with local/parameter types narrowed by `is`/`is!` in `cond`.
    pub(super) fn with_narrowed<T>(
        &mut self,
        cond: &DartExpr,
        negated: bool,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = self.apply_narrowed(cond, negated);
        let answer = run(self);
        self.restore_narrowed(saved);
        answer
    }

    /// Narrows the rest of a block after `if (cond) <always exits>;`.
    pub(super) fn narrow_after_guard(&mut self, stmt: &DartStmt, saved: &mut SavedNarrow) {
        if let DartStmt::If {
            cond,
            then_branch,
            else_branch: None,
            ..
        } = stmt
            && always_exits(then_branch)
        {
            saved.extend(self.apply_narrowed(cond, true));
        }
    }

    /// Hides narrowed types for outer declarations shadowed by `names` (e.g.
    /// `catch` or `switch` pattern bindings that do not push a `Frame`).
    pub(super) fn without_narrowed<T>(
        &mut self,
        names: impl Iterator<Item = impl AsRef<str>>,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let mut saved = SavedNarrow::new();
        for name in names {
            if let Some(id) = self.declaration(name.as_ref()).and_then(Declared::id)
                && let Some(ty) = self.since.narrowed.remove(&id)
            {
                saved.push((id, Some(ty)));
            }
        }
        let answer = run(self);
        self.restore_narrowed(saved);
        answer
    }

    /// Clears narrowing while scanning, following, or replaying a closure so a
    /// deferred call never assumes an outer `is` guard still holds.
    pub(super) fn clear_narrowed<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        let saved = std::mem::take(&mut self.since.narrowed);
        let answer = run(self);
        self.since.narrowed = saved;
        self.since
            .narrowed
            .retain(|id, _| !self.since.demoted.contains(id));
        answer
    }

    fn apply_narrowed(&mut self, cond: &DartExpr, negated: bool) -> SavedNarrow {
        let mut items = Vec::new();
        narrow_conditions(cond, negated, &mut items);
        let mut saved = Vec::new();
        for (name, ty) in items {
            let Some(id) = self.declaration(name).and_then(Declared::id) else {
                continue;
            };
            if !self.since.demoted.contains(&id)
                && !self.rebound.contains(name)
                && self.can_narrow_to(ty)
            {
                let prev = self.since.narrowed.insert(id, ty.clone());
                saved.push((id, prev));
            }
        }
        saved
    }

    pub(super) fn restore_narrowed(&mut self, saved: SavedNarrow) {
        for (id, prev) in saved.into_iter().rev() {
            match prev {
                Some(ty) if !self.since.demoted.contains(&id) => {
                    drop(self.since.narrowed.insert(id, ty));
                }
                _ => drop(self.since.narrowed.remove(&id)),
            }
        }
    }

    fn can_narrow_to(&self, ty: &DartType) -> bool {
        let DartType::Named { name, .. } = ty.non_nullable() else {
            return false;
        };
        !self.is_type_param(name)
            && !self.project.index.enum_members.contains_key(name.as_str())
            && self.value_of_type(Some(ty)) != Value::Unknown
    }

    fn is_type_param(&self, name: &str) -> bool {
        let in_class = self
            .class
            .is_some_and(|class| class.type_params.iter().any(|param| param == name));
        let in_fn = self.project.functions.get(self.current).is_some_and(|func| {
            matches!(&func.code, Code::Function(f) if f.type_params.iter().any(|param| param == name))
        });
        in_class || in_fn
    }
}

fn narrow_conditions<'e>(
    expr: &'e DartExpr,
    negated: bool,
    out: &mut Vec<(&'e str, &'e DartType)>,
) {
    if let Some(pair) = is_ident_check(expr, negated) {
        out.push(pair);
    } else if let DartExpr::Binary {
        op, left, right, ..
    } = expr
        && ((!negated && op == "&&") || (negated && op == "||"))
    {
        narrow_conditions(left, negated, out);
        narrow_conditions(right, negated, out);
    }
}

fn is_ident_check(expr: &DartExpr, negated: bool) -> Option<(&str, &DartType)> {
    let DartExpr::Is {
        expr: inner,
        ty,
        negated: is_neg,
        ..
    } = expr
    else {
        return None;
    };
    let DartExpr::Ident(name) = inner.as_ref() else {
        return None;
    };
    (*is_neg == negated).then_some((name.as_str(), ty))
}

fn always_exits(stmts: &[DartStmt]) -> bool {
    stmts.last().is_some_and(|stmt| {
        matches!(
            stmt,
            DartStmt::Return(..)
                | DartStmt::Break(_)
                | DartStmt::Continue(_)
                | DartStmt::Rethrow(_)
                | DartStmt::Expr(DartExpr::Throw(_), _)
        )
    })
}
