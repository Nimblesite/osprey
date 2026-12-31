//! Open numeric literals and head-settlement helpers on [`InferCtx`].

use super::InferCtx;
use crate::numeric::Numeric;
use crate::ty::{Type, VarId};
use std::collections::BTreeSet;

impl InferCtx {
    /// A variable for a numeric literal whose context may still pick its type
    /// among `default`'s family ([TYPE-NUMERIC-LITERAL]).
    pub(crate) fn fresh_literal(&mut self, default: Numeric) -> Type {
        let var = self.fresh();
        self.literals.resize(self.subst.len() - 1, None);
        self.literals.push(Some(default));
        var
    }

    /// The default of a variable that is an open numeric literal.
    pub(crate) fn literal_default(&self, id: VarId) -> Option<Numeric> {
        self.literals
            .get(usize::try_from(id).ok()?)
            .copied()
            .flatten()
    }

    /// Whether `t` is still an open numeric literal.
    pub(crate) fn is_open_literal(&mut self, t: &Type) -> bool {
        matches!(self.prune(t), Type::Var(id) if self.literal_default(id).is_some())
    }

    /// Whether arithmetic must settle this open float literal to `float` now
    /// [TYPE-NUMERIC-LITERAL].
    pub(crate) fn is_open_float_literal(&mut self, t: &Type) -> bool {
        matches!(self.prune(t), Type::Var(id) if self.literal_default(id).is_some_and(Numeric::is_float))
    }

    /// Return the free variables in `t` after fixing its open numeric literals
    /// to their defaults. Each default is concrete, so it adds no new variables.
    pub(crate) fn free_vars_after_defaulting(&mut self, t: &Type) -> BTreeSet<VarId> {
        let mut free = BTreeSet::new();
        self.free_vars(t, &mut free);
        if !self.literals.is_empty() {
            free.retain(|id| {
                let Some(default) = self.literal_default(*id) else {
                    return true;
                };
                self.bind(*id, Type::prim(default.name()));
                false
            });
        }
        self.settle_bottoms_in(t, &mut free);
        free
    }

    /// [`Self::expose`] for a rule that must act on the shape now: a literal
    /// has nothing further to wait for, so it takes its default here.
    pub(crate) fn expose_settled(&mut self, t: &Type) -> Type {
        self.settle_head(t);
        self.expose(t)
    }

    /// Default an outer literal without exposing aliases or walking its fields.
    pub(crate) fn settle_head(&mut self, t: &Type) {
        if let Type::Var(id) = t {
            let root = self.compress(*id);
            self.settle_literal(root);
        }
    }

    /// The unbound, non-literal root variable holding `t` open, if any.
    pub(crate) fn undecided_var(&self, t: &Type) -> Option<VarId> {
        let mut head = t;
        while let Type::Var(id) = head {
            match self.binding(*id) {
                Some(bound) => head = bound,
                None => return self.literal_default(*id).is_none().then_some(*id),
            }
        }
        None
    }

    /// Whether nothing has decided `t` and no literal default could.
    pub(crate) fn is_undecided(&self, t: &Type) -> bool {
        self.undecided_var(t).is_some()
    }

    /// `t` as a diagnostic names it: an open literal reads as its default, the
    /// type it will have unless something decides otherwise.
    pub(crate) fn displayed(&mut self, t: &Type) -> Type {
        let applied = self.apply(t);
        crate::ty::map_type_vars(&applied, &mut |id| match self.literal_default(id) {
            Some(default) => Type::prim(default.name()),
            None => Type::Var(id),
        })
        .shown()
    }

    /// Fix to its default every literal nothing has decided.
    pub(crate) fn settle_all_literals(&mut self) {
        self.settle_all_bottoms();
        for (idx, (slot, default)) in self.subst.iter_mut().zip(&self.literals).enumerate() {
            if let (None, Some(default)) = (&*slot, default) {
                *slot = Some(Type::prim(default.name()));
                self.bound += 1;
                if let Ok(id) = VarId::try_from(idx) {
                    self.bound_log.push(id);
                }
            }
        }
    }

    fn settle_literal(&mut self, id: VarId) {
        if let Some(default) = self.literal_default(id)
            && self.binding(id).is_none()
        {
            self.bind(id, Type::prim(default.name()));
        }
    }
}
