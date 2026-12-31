//! Type checking: obligations.
use super::{BTreeSet, Checker, Scheme, Type, TypeEnv, VarId};

#[cfg(test)]
std::thread_local! {
    pub(super) static CONNECTION_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Checker {
    /// Generalize `ty`, carrying every built-in obligation recorded on a
    /// variable this scheme quantifies ([`Scheme::obligations`]).
    pub(super) fn generalize_with_obligations(&mut self, env: &TypeEnv, ty: &Type) -> Scheme {
        self.resolve_field_uses();
        let ty_fv = self.ctx.free_vars_after_defaulting(ty);
        let applied_ty = self.ctx.apply(ty);
        if ty_fv.is_empty() {
            return Scheme::mono(applied_ty);
        }
        let reachable = self.reachable_obligations(&ty_fv);
        let external = self.external_vars(env, &ty_fv, &reachable);
        let vars: Vec<VarId> = ty_fv.difference(&external).copied().collect();
        if vars.is_empty() {
            return Scheme::mono(applied_ty);
        }
        self.finish_generalized(applied_ty, vars, &external, &reachable)
    }

    fn finish_generalized(
        &mut self,
        ty: Type,
        mut vars: Vec<VarId>,
        external: &BTreeSet<VarId>,
        reachable: &[usize],
    ) -> Scheme {
        if !reachable.is_empty() {
            return self.generalize_reachable(ty, vars, external, reachable);
        }
        vars.retain(|v| self.ctx.literal_default(*v).is_none());
        Scheme::poly(vars, ty)
    }

    fn generalize_reachable(
        &mut self,
        ty: Type,
        mut vars: Vec<VarId>,
        external: &BTreeSet<VarId>,
        reachable: &[usize],
    ) -> Scheme {
        self.connect_reachable(reachable, external, &mut vars);
        self.prune_non_callable_arith(&ty, reachable, &mut vars);
        let (obligations, pinned) = self.split_reachable(reachable, &vars);
        vars.retain(|v| !pinned.contains(v) && self.ctx.literal_default(*v).is_none());
        Scheme {
            vars,
            ty,
            obligations,
        }
    }

    fn prune_non_callable_arith(&self, ty: &Type, reachable: &[usize], vars: &mut Vec<VarId>) {
        if !matches!(ty, Type::Fun { .. }) {
            let pinned = self.arith_vars_at(reachable);
            vars.retain(|var| !pinned.contains(var));
        }
    }

    fn reachable_obligations(&mut self, seeds: &BTreeSet<VarId>) -> Vec<usize> {
        self.obligation_index.sync(&self.ctx, &self.builtin_uses);
        self.obligation_index
            .reachable_from(&self.ctx, &self.builtin_uses, seeds)
    }

    fn external_vars(
        &self,
        env: &TypeEnv,
        ty_fv: &BTreeSet<VarId>,
        reachable: &[usize],
    ) -> BTreeSet<VarId> {
        let mut wanted = ty_fv.clone();
        for &idx in reachable {
            if let Some((_, ty)) = self.builtin_uses.get(idx) {
                self.ctx.free_vars(ty, &mut wanted);
            }
        }
        env.free_vars_among(&self.ctx, Some(&wanted))
    }

    /// Field relations can mention callback variables absent from the visible
    /// function signature. Quantify their entire connected component together.
    #[cfg(test)]
    pub(super) fn generalize_connected_obligations(
        &mut self,
        external: &BTreeSet<VarId>,
        vars: &mut Vec<VarId>,
    ) {
        let seeds: BTreeSet<VarId> = vars.iter().copied().collect();
        let reachable = self.reachable_obligations(&seeds);
        self.connect_reachable(&reachable, external, vars);
    }

    fn connect_reachable(
        &mut self,
        reachable: &[usize],
        external: &BTreeSet<VarId>,
        vars: &mut Vec<VarId>,
    ) {
        for &idx in reachable {
            if let Some((_, ty)) = self.builtin_uses.get_mut(idx) {
                self.ctx.apply_in_place(ty);
            }
        }
        let mut joined = vec![false; reachable.len()];
        let mut connected: BTreeSet<_> = vars.iter().copied().collect();
        while self.grow_connected(reachable, &mut joined, external, &mut connected) {}
        *vars = connected.into_iter().collect();
    }

    fn grow_connected(
        &self,
        reachable: &[usize],
        joined: &mut [bool],
        external: &BTreeSet<VarId>,
        connected: &mut BTreeSet<VarId>,
    ) -> bool {
        let before = connected.len();
        for (&idx, slot) in reachable.iter().zip(joined) {
            if !*slot
                && let Some((_, ty)) = self.builtin_uses.get(idx)
                && holds_var(ty, &|var| connected.contains(&var))
            {
                *slot = true;
                self.collect_connected(ty, external, connected);
            }
        }
        connected.len() > before
    }

    fn collect_connected(
        &self,
        ty: &Type,
        external: &BTreeSet<VarId>,
        connected: &mut BTreeSet<VarId>,
    ) {
        #[cfg(test)]
        CONNECTION_SCANS.with(|scans| scans.set(scans.get() + 1));
        let mut free = BTreeSet::new();
        self.ctx.free_vars(ty, &mut free);
        connected.extend(free.difference(external));
    }

    /// Every type variable a pending arithmetic overload among `indices` rests on.
    fn arith_vars_at(&self, indices: &[usize]) -> BTreeSet<VarId> {
        let mut vars = BTreeSet::new();
        for &idx in indices {
            if let Some((name, ty)) = self.builtin_uses.get(idx)
                && crate::expr::is_deferred_arith(name)
            {
                self.ctx.free_vars(ty, &mut vars);
            }
        }
        vars
    }

    /// Extract reachable obligations resting on `vars` into `deferred`,
    /// returning the arithmetic operand variables pinned by kept obligations.
    fn split_reachable(
        &mut self,
        reachable: &[usize],
        vars: &[VarId],
    ) -> (Vec<(String, Type)>, BTreeSet<VarId>) {
        let (moved, kept) = self.partition_reachable(reachable, vars);
        let deferred = moved
            .iter()
            .filter_map(|&idx| self.builtin_uses.get(idx).cloned())
            .collect();
        let pinned = self.arith_vars_at(&kept);
        if !moved.is_empty() {
            self.remove_builtin_uses_at(&moved);
        }
        (deferred, pinned)
    }

    fn partition_reachable(&self, reachable: &[usize], vars: &[VarId]) -> (Vec<usize>, Vec<usize>) {
        let (mut moved, mut kept) = (Vec::new(), Vec::new());
        for &idx in reachable {
            let Some((name, ty)) = self.builtin_uses.get(idx) else {
                continue;
            };
            if should_defer(name, ty, vars) {
                moved.push(idx);
            } else {
                kept.push(idx);
            }
        }
        (moved, kept)
    }
}

fn should_defer(name: &str, ty: &Type, vars: &[VarId]) -> bool {
    holds_var(ty, &|var| vars.binary_search(&var).is_ok())
        && !crate::expr::is_monomorphic_arith(name)
        && (!crate::expr::is_deferred_arith(name)
            || !holds_var(ty, &|var| vars.binary_search(&var).is_err()))
        && !crate::builtin_constraints::fixed_numeric_operand(name, ty)
}

/// Whether substituted `ty` holds a variable `wanted` accepts, stopping at the
/// first. Generalization asks this of every reachable obligation, so it must
/// not allocate.
fn holds_var(ty: &Type, wanted: &dyn Fn(VarId) -> bool) -> bool {
    match ty {
        Type::Var(var) => wanted(*var),
        Type::Fun { params, ret } => {
            params.iter().any(|param| holds_var(param, wanted)) || holds_var(ret, wanted)
        }
        Type::Con { args, .. } | Type::Union { variants: args, .. } => {
            args.iter().any(|arg| holds_var(arg, wanted))
        }
        Type::Record { fields, .. } => fields.values().any(|field| holds_var(field, wanted)),
    }
}
