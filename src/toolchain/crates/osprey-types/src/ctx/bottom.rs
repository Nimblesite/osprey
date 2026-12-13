//! `never` assigned into an undecided variable [TYPE-NEVER-BOTTOM]. `never`
//! has no values, so it fits every slot; binding the slot to `never` would
//! wrongly refuse the next value that decides it (`max(n, fail())`). The
//! variable stays open with `never` as its lower bound, and becomes `never`
//! only if nothing else decides it.

use super::InferCtx;
use crate::ty::{names, Type, VarId};
use std::collections::BTreeSet;

impl InferCtx {
    /// Record that a `never` value flowed into the open variable `id`.
    pub(crate) fn assign_bottom(&mut self, id: VarId) {
        let _ = self.bottoms.insert(id);
    }

    /// A bottom variable bound to another variable hands its bound on.
    pub(super) fn carry_bottom(&mut self, id: VarId, t: &Type) {
        if let Type::Var(next) = t
            && self.bottoms.remove(&id)
        {
            let _ = self.bottoms.insert(*next);
        }
    }

    /// Settle the bottom variable `t` finally returns to `never` when no
    /// parameter mentions it: only produced, it is best as the least type.
    /// Any other bottom variable in `free` is consumed too, so it generalizes
    /// rather than meeting a later `never` (`fn f(n) = satAdd(fail(), n)` is
    /// `n -> n`, `fn g(x: never) = x` is `never -> never`).
    pub(super) fn settle_bottoms_in(&mut self, t: &Type, free: &mut BTreeSet<VarId>) {
        if self.bottoms.is_empty() {
            return;
        }
        let (mut params, mut tail) = (BTreeSet::new(), self.prune(t));
        while let Type::Fun { params: ps, ret } = tail {
            for p in &ps {
                self.free_vars(p, &mut params);
            }
            tail = self.prune(&ret);
        }
        for id in free
            .intersection(&self.bottoms)
            .copied()
            .collect::<Vec<_>>()
        {
            let _ = self.bottoms.remove(&id);
            if tail == Type::Var(id) && !params.contains(&id) {
                let _ = free.remove(&id);
                self.settle_bottom(id);
            }
        }
    }

    /// A declared binder is rigid ([TYPE-GENERICS-FN]): a `never` that flowed
    /// into it decides nothing, so it generalizes as the binder instead of
    /// settling to `never` (`fn fail<T>(m) -> T = perform E.abort(m)` stays
    /// `forall T`, so `fail<string>(m)` holds).
    pub(crate) fn keep_binders_open(&mut self, declared: &[Type]) {
        for param in declared {
            if let Type::Var(id) = self.apply(param) {
                let _ = self.bottoms.remove(&id);
            }
        }
    }

    /// Settle every bottom variable nothing decided.
    pub(super) fn settle_all_bottoms(&mut self) {
        for id in std::mem::take(&mut self.bottoms) {
            self.settle_bottom(id);
        }
    }

    fn settle_bottom(&mut self, id: VarId) {
        let _ = self.bottoms.remove(&id);
        if !self.is_bound(id) {
            self.bind(id, Type::con(names::NEVER, Vec::new()));
        }
    }
}
