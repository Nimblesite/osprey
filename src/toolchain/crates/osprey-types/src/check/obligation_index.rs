//! Live free-variable index over `Checker::builtin_uses`, so generalizing one
//! binding visits only obligations reachable from its own variables instead of
//! every pending obligation in the program ([ANALYZER-PERF-INFER]).

use crate::ctx::InferCtx;
use crate::ty::{Type, VarId};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Default)]
pub(crate) struct ObligationIndex {
    scanned: usize,
    bound_synced: usize,
    var_to_obs: HashMap<VarId, Vec<usize>>,
}

impl ObligationIndex {
    pub(crate) fn reset(&mut self) {
        self.scanned = 0;
        self.bound_synced = 0;
        self.var_to_obs.clear();
    }

    /// Bring the index in step with new bindings and appended `uses`.
    pub(crate) fn sync(&mut self, ctx: &InferCtx, uses: &[(String, Type)]) {
        if self.scanned > uses.len() {
            self.reset();
        }
        self.propagate_bindings(ctx);
        for (offset, (_, ty)) in uses.iter().skip(self.scanned).enumerate() {
            let index = self.scanned + offset;
            let mut free = BTreeSet::new();
            ctx.free_vars(ty, &mut free);
            for var in free {
                self.var_to_obs.entry(var).or_default().push(index);
            }
        }
        self.scanned = uses.len();
    }

    fn propagate_bindings(&mut self, ctx: &InferCtx) {
        let (_, log) = ctx.bindings_made();
        if !self.var_to_obs.is_empty() {
            for &bound in log.get(self.bound_synced..).unwrap_or_default() {
                if let Some(indices) = self.var_to_obs.remove(&bound) {
                    self.rebind(ctx, bound, &indices);
                }
            }
        }
        self.bound_synced = log.len();
    }

    fn rebind(&mut self, ctx: &InferCtx, bound: VarId, indices: &[usize]) {
        let mut expanded = BTreeSet::new();
        ctx.free_vars(&Type::Var(bound), &mut expanded);
        for var in expanded {
            let slot = self.var_to_obs.entry(var).or_default();
            slot.extend(indices.iter().copied());
            if slot.len() > 8 {
                slot.sort_unstable();
                slot.dedup();
            }
        }
    }

    /// Sorted indices of all obligations reachable from `seeds` through shared
    /// unbound variables.
    pub(crate) fn reachable_from(
        &self,
        ctx: &InferCtx,
        uses: &[(String, Type)],
        seeds: &BTreeSet<VarId>,
    ) -> Vec<usize> {
        let mut queue: Vec<VarId> = seeds.iter().copied().collect();
        let mut seen: HashSet<VarId> = seeds.iter().copied().collect();
        let (mut visited, mut reachable) = (HashSet::new(), Vec::new());
        while let Some(var) = queue.pop() {
            let obs = self.var_to_obs.get(&var).into_iter().flatten().copied();
            for idx in obs.filter(|idx| visited.insert(*idx)) {
                reachable.push(idx);
                enqueue_vars(ctx, uses.get(idx), &mut seen, &mut queue);
            }
        }
        reachable.sort_unstable();
        reachable
    }

    /// O(k) index update when `builtin_uses` truncates a suffix `first..`.
    pub(crate) fn on_truncated(
        &mut self,
        ctx: &InferCtx,
        first: usize,
        removed: &[(String, Type)],
    ) {
        if self.scanned <= first {
            return;
        }
        self.propagate_bindings(ctx);
        let mut vars = BTreeSet::new();
        for (_, ty) in removed.iter().take(self.scanned - first) {
            ctx.free_vars(ty, &mut vars);
        }
        self.scanned = first;
        self.drop_suffix_vars(first, vars);
    }

    fn drop_suffix_vars(&mut self, first: usize, vars: BTreeSet<VarId>) {
        for var in vars {
            if let Some(list) = self.var_to_obs.get_mut(&var) {
                list.retain(|&idx| idx < first);
                if list.is_empty() {
                    drop(self.var_to_obs.remove(&var));
                }
            }
        }
    }

    /// General index update when `removed` (sorted) is compacted out.
    pub(crate) fn on_removed(&mut self, removed: &[usize]) {
        let Some(&first) = removed.first() else {
            return;
        };
        if self.scanned <= first {
            return;
        }
        self.scanned -= removed.partition_point(|&i| i < self.scanned);
        self.var_to_obs.retain(|_, list| {
            let _ = crate::fields::remap_indices(list, removed, first);
            !list.is_empty()
        });
    }
}

fn enqueue_vars(
    ctx: &InferCtx,
    entry: Option<&(String, Type)>,
    seen: &mut HashSet<VarId>,
    queue: &mut Vec<VarId>,
) {
    let Some((_, ty)) = entry else {
        return;
    };
    let mut free = BTreeSet::new();
    ctx.free_vars(ty, &mut free);
    for var in free {
        if seen.insert(var) {
            queue.push(var);
        }
    }
}
