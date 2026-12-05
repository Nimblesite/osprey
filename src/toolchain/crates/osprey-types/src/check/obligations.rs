//! Type checking: obligations.
use super::{generalize, BTreeSet, Checker, Scheme, SplitObligations, Type, TypeEnv, VarId};

#[cfg(test)]
std::thread_local! {
    pub(super) static CONNECTION_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Checker {
    /// Generalize `ty`, carrying every built-in obligation recorded on a
    /// variable this scheme quantifies ([`Scheme::obligations`]).
    ///
    /// An obligation on a variable that generalizes cannot be discharged here —
    /// the body never says what the type is — but it is not vacuous either: it
    /// binds at every call site. Keeping it in the flat list as well would
    /// report the wrapper itself, which is not an error, so the obligation
    /// MOVES into the scheme.
    pub(super) fn generalize_with_obligations(&mut self, env: &TypeEnv, ty: &Type) -> Scheme {
        self.resolve_field_uses();
        let (mut scheme, external) = generalize(&mut self.ctx, env, ty, &self.builtin_uses);
        if scheme.vars.is_empty() {
            return scheme;
        }
        self.generalize_connected_obligations(&external, &mut scheme.vars);
        // A computed numeric value has one representation. Only a callable
        // may instantiate its division relation at different operand widths.
        if !matches!(scheme.ty, Type::Fun { .. }) {
            let pinned = self.arith_operand_vars(&self.builtin_uses);
            scheme.vars.retain(|var| !pinned.contains(var));
        }
        let (deferred, kept) = self.split_obligations(&scheme.vars);
        // Quantifying a variable that still carries a pending arithmetic
        // overload would hand every call site its own fresh copy, so no use
        // could ever inform the choice and the definition would default to
        // integer with nothing having looked at it. Keeping it monomorphic is
        // what lets `gpuFold(0.0, plus)` type `plus` at float.
        let pinned = self.arith_operand_vars(&kept);
        scheme
            .vars
            .retain(|v| !pinned.contains(v) && self.ctx.literal_default(*v).is_none());
        self.builtin_uses = kept;
        scheme.obligations = deferred;
        scheme
    }

    /// Field relations can mention callback variables absent from the visible
    /// function signature. Quantify their entire connected component together.
    pub(super) fn generalize_connected_obligations(
        &mut self,
        external: &BTreeSet<VarId>,
        vars: &mut Vec<VarId>,
    ) {
        // No bindings change while finding the connected component. Substituted,
        // an obligation is tested for the component without a set; only one
        // that joins it has its variables collected, once.
        for (_, ty) in &mut self.builtin_uses {
            self.ctx.apply_in_place(ty);
        }
        let mut joined = vec![false; self.builtin_uses.len()];
        let mut connected: BTreeSet<_> = vars.iter().copied().collect();
        loop {
            let before = connected.len();
            for ((_, ty), joined) in self.builtin_uses.iter().zip(&mut joined) {
                if !*joined && holds_var(ty, &|var| connected.contains(&var)) {
                    *joined = true;
                    #[cfg(test)]
                    CONNECTION_SCANS.with(|scans| scans.set(scans.get() + 1));
                    let mut free = BTreeSet::new();
                    self.ctx.free_vars(ty, &mut free);
                    connected.extend(free.difference(external));
                }
            }
            if connected.len() == before {
                *vars = connected.into_iter().collect();
                return;
            }
        }
    }

    /// Every type variable a pending arithmetic overload rests on.
    pub(super) fn arith_operand_vars(&self, obligations: &[(String, Type)]) -> BTreeSet<VarId> {
        let mut vars = BTreeSet::new();
        for (name, ty) in obligations {
            if crate::expr::is_deferred_arith(name) {
                self.ctx.free_vars(ty, &mut vars);
            }
        }
        vars
    }

    /// Split the recorded built-in uses into those resting on `vars` (deferred
    /// to each instantiation) and those that stay for [`Self::validate_builtin_uses`].
    pub(super) fn split_obligations(&mut self, vars: &[VarId]) -> SplitObligations {
        let bindings = self.ctx.bound_count();
        let checked = self.checked_field_prefix(bindings);
        let mut kept = self.take_builtin_uses();
        let mut checked_kept = 0;
        let mut deferred = Vec::new();
        let mut active = Vec::with_capacity(kept.len());
        for (index, (name, mut ty)) in kept.drain(..).enumerate() {
            self.ctx.apply_in_place(&mut ty);
            // A monomorphic arithmetic overload never travels into a scheme: it is
            // settled once for the whole program
            // ([`Checker::deferred_arith`]), and the variables it rests on stay
            // monomorphic so every use of the definition constrains the SAME
            // choice.
            // A local result depends on its enclosing function's operands.
            // Generalize the relation only when every variable travels with it.
            // `ty` is substituted, so its `Var`s are exactly its free variables;
            // asking about them directly builds no set per obligation.
            let defer = holds_var(&ty, &|var| vars.contains(&var))
                && !crate::expr::is_monomorphic_arith(&name)
                && (!crate::expr::is_deferred_arith(&name)
                    || !holds_var(&ty, &|var| !vars.contains(&var)))
                && !crate::builtin_constraints::fixed_numeric_operand(&name, &ty);
            if defer {
                deferred.push((name, ty));
            } else if !crate::fields::resolvable(&name)
                && !crate::expr::is_deferred_arith(&name)
                && !holds_var(&ty, &|_| true)
            {
                self.ground_uses.push((name, ty));
            } else {
                checked_kept += usize::from(index < checked);
                active.push((name, ty));
            }
        }
        // Retained field relations were already checked at these bindings.
        // Applying the substitution cannot decide an unresolved receiver.
        self.field_uses_prefix = Some((bindings, checked_kept));
        (deferred, active)
    }
}

/// Whether substituted `ty` holds a variable `wanted` accepts, stopping at the
/// first. Generalization asks this of every pending obligation, so it must not
/// allocate ([`Checker::split_obligations`]).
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
