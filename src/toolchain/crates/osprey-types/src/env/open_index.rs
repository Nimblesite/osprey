//! An index over one frame's possibly-open schemes, so asking which variables
//! the environment still holds does not walk every scheme.
//!
//! Each scheme stays indexed under its currently-unbound free variables. When
//! unification binds a variable, `sync` replaces that variable in the index
//! with the binding's live free variables once, so resolved schemes leave the
//! index and shadowed frames stay indexed without linear fallback.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{OpenScheme, TypeEnv};
use crate::ctx::{CtxId, InferCtx};
use crate::ty::{Type, VarId};

/// A frame with fewer open schemes than this is walked: an index costs more.
const INDEXED_FROM: usize = 32;

type Schemes = HashMap<String, Arc<OpenScheme>>;

/// Built on the first question a large frame is asked, then kept in step with
/// the frame's own writes. A copied frame builds its own.
#[derive(Debug, Default)]
pub(super) struct OpenIndex(Mutex<Option<Built>>);

impl Clone for OpenIndex {
    fn clone(&self) -> Self {
        Self::default()
    }
}

#[derive(Debug)]
struct Entry {
    name: String,
    scheme: Arc<OpenScheme>,
    vars: Vec<VarId>,
}

#[derive(Debug)]
struct Built {
    ctx: CtxId,
    /// How much of the context's binding log this index has read.
    synced: usize,
    /// Each live unbound variable and the entry keys holding it free.
    roots: HashMap<VarId, Vec<usize>>,
    /// Every indexed entry keyed by `key(&scheme)`.
    entries: HashMap<usize, Entry>,
    /// Newly added entries whose syntactic roots may already be bound in `ctx`.
    pending: Vec<usize>,
    #[cfg(test)]
    witnesses: HashMap<usize, (String, Arc<OpenScheme>)>,
}

fn key(scheme: &Arc<OpenScheme>) -> usize {
    Arc::as_ptr(scheme).addr()
}

impl OpenIndex {
    fn built(&mut self) -> Option<&mut Built> {
        self.0
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
    }

    /// The frame bound `scheme` under `name`.
    pub(super) fn add(&mut self, name: &str, scheme: &Arc<OpenScheme>) {
        if let Some(built) = self.built() {
            built.insert_entry(name, scheme);
        }
    }

    /// The frame dropped `scheme`.
    pub(super) fn remove(&mut self, scheme: &Arc<OpenScheme>) {
        let Some(built) = self.built() else {
            return;
        };
        built.remove_entry(key(scheme));
    }

    /// Collect free variables of `open` excluding names in `hiding`.
    pub(super) fn collect(
        &self,
        open: &Schemes,
        ctx: &InferCtx,
        hiding: &[&HashSet<String>],
        wanted: Option<&BTreeSet<VarId>>,
        out: &mut BTreeSet<VarId>,
    ) {
        let mut guard: MutexGuard<'_, Option<Built>> =
            self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (id, log) = ctx.bindings_made();
        let built = match &mut *guard {
            Some(built) if built.ctx == id => built,
            slot => slot.insert(Built::new(open, id, log.len())),
        };
        built.sync(ctx, log);
        built.collect(ctx, hiding, wanted, out);
        drop(guard);
    }

    /// Collect free variables of every open scheme in this frame (including shadowed).
    pub(super) fn collect_all(
        &self,
        open: &Schemes,
        ctx: &InferCtx,
        wanted: Option<&BTreeSet<VarId>>,
        out: &mut BTreeSet<VarId>,
    ) {
        if open.len() >= INDEXED_FROM {
            self.collect(open, ctx, &[], wanted, out);
            return;
        }
        let keep = |var| wanted.is_none_or(|wanted| wanted.contains(&var));
        for scheme in open.values() {
            scheme_free_vars(ctx, scheme, &keep, out);
        }
    }
}

impl Built {
    fn new(open: &Schemes, ctx: CtxId, synced: usize) -> Self {
        let mut built = Built {
            ctx,
            synced,
            roots: HashMap::new(),
            entries: HashMap::new(),
            pending: Vec::new(),
            #[cfg(test)]
            witnesses: HashMap::new(),
        };
        for (name, scheme) in open {
            built.insert_entry(name, scheme);
        }
        built
    }

    fn insert_entry(&mut self, name: &str, scheme: &Arc<OpenScheme>) {
        let k = key(scheme);
        let vars: Vec<VarId> = scheme.roots.iter().copied().collect();
        for &var in &vars {
            self.roots.entry(var).or_default().push(k);
        }
        let entry = Entry {
            name: name.to_owned(),
            scheme: Arc::clone(scheme),
            vars,
        };
        drop(self.entries.insert(k, entry));
        self.pending.push(k);
        #[cfg(test)]
        self.note_witness(k, name, scheme);
    }

    #[cfg(test)]
    fn note_witness(&mut self, k: usize, name: &str, scheme: &Arc<OpenScheme>) {
        if super::is_witness(&scheme.scheme) {
            drop(
                self.witnesses
                    .insert(k, (name.to_owned(), Arc::clone(scheme))),
            );
        }
    }

    fn remove_entry(&mut self, k: usize) {
        if let Some(entry) = self.entries.remove(&k) {
            self.unlink_vars(k, &entry.vars);
        }
        self.pending.retain(|&other| other != k);
        #[cfg(test)]
        drop(self.witnesses.remove(&k));
    }

    fn unlink_vars(&mut self, k: usize, vars: &[VarId]) {
        for var in vars {
            if let Some(list) = self.roots.get_mut(var) {
                list.retain(|&other| other != k);
                if list.is_empty() {
                    drop(self.roots.remove(var));
                }
            }
        }
    }

    /// Re-index any scheme whose root became bound in `ctx`.
    fn sync(&mut self, ctx: &InferCtx, log: &[VarId]) {
        self.sync_pending(ctx);
        for &bound in log.get(self.synced..).unwrap_or_default() {
            if let Some(keys) = self.roots.remove(&bound) {
                self.expand_bound(ctx, bound, &keys);
            }
        }
        self.synced = log.len();
    }

    fn sync_pending(&mut self, ctx: &InferCtx) {
        for k in std::mem::take(&mut self.pending) {
            let Some((old, live)) = self.entries.get_mut(&k).and_then(|entry| {
                entry.vars.iter().any(|&v| ctx.is_bound(v)).then(|| {
                    let live = live_vars_of(ctx, &entry.scheme);
                    let old = std::mem::replace(&mut entry.vars, live.clone());
                    (old, live)
                })
            }) else {
                continue;
            };
            self.unlink_vars(k, &old);
            for var in live {
                self.roots.entry(var).or_default().push(k);
            }
        }
    }

    fn expand_bound(&mut self, ctx: &InferCtx, bound: VarId, keys: &[usize]) {
        let mut expanded = BTreeSet::new();
        ctx.free_vars(&Type::Var(bound), &mut expanded);
        for &k in keys {
            let Some(entry) = self.entries.get_mut(&k) else {
                continue;
            };
            entry.vars.retain(|&v| v != bound);
            for &nv in &expanded {
                if !entry.scheme.scheme.vars.contains(&nv) && !entry.vars.contains(&nv) {
                    entry.vars.push(nv);
                    self.roots.entry(nv).or_default().push(k);
                }
            }
        }
    }

    fn collect(
        &self,
        ctx: &InferCtx,
        hiding: &[&HashSet<String>],
        wanted: Option<&BTreeSet<VarId>>,
        out: &mut BTreeSet<VarId>,
    ) {
        let hidden = |name: &str| hiding.iter().any(|names| names.contains(name));
        #[cfg(test)]
        self.collect_witnesses(ctx, &hidden, wanted, out);
        let visible =
            |var: &VarId| !ctx.is_bound(*var) && self.has_visible_entry(*var, hiding, &hidden);
        match wanted {
            Some(wanted) => out.extend(wanted.iter().copied().filter(visible)),
            None => out.extend(self.roots.keys().copied().filter(visible)),
        }
    }

    #[cfg(test)]
    fn collect_witnesses(
        &self,
        ctx: &InferCtx,
        hidden: &dyn Fn(&str) -> bool,
        wanted: Option<&BTreeSet<VarId>>,
        out: &mut BTreeSet<VarId>,
    ) {
        for (name, scheme) in self.witnesses.values() {
            if !hidden(name) {
                let keep = |var| wanted.is_none_or(|wanted| wanted.contains(&var));
                scheme_free_vars(ctx, scheme, &keep, out);
            }
        }
    }

    fn has_visible_entry(
        &self,
        var: VarId,
        hiding: &[&HashSet<String>],
        hidden: &dyn Fn(&str) -> bool,
    ) -> bool {
        self.roots.get(&var).is_some_and(|keys| {
            if hiding.is_empty() {
                !keys.is_empty()
            } else {
                keys.iter()
                    .any(|k| self.entries.get(k).is_some_and(|e| !hidden(&e.name)))
            }
        })
    }
}

fn live_vars_of(ctx: &InferCtx, open: &OpenScheme) -> Vec<VarId> {
    let mut free = BTreeSet::new();
    for root in &open.roots {
        ctx.free_vars(&Type::Var(*root), &mut free);
    }
    for q in &open.scheme.vars {
        let _ = free.remove(q);
    }
    free.into_iter().collect()
}

impl TypeEnv {
    /// [`TypeEnv::free_vars`], only those in `wanted` when it is given: what
    /// generalizing one type asks. A frame with many open schemes always
    /// answers from its index, filtering hidden names per candidate variable.
    pub(crate) fn free_vars_among(
        &self,
        ctx: &InferCtx,
        wanted: Option<&BTreeSet<VarId>>,
    ) -> BTreeSet<VarId> {
        let mut out = BTreeSet::new();
        let mut hiding: Vec<&HashSet<String>> = Vec::new();
        for frame in self.frames() {
            collect_frame_open(frame, ctx, &hiding, wanted, &mut out);
            if !frame.shadows_open.is_empty() {
                hiding.push(&frame.shadows_open);
            }
        }
        out
    }
}

fn collect_frame_open(
    frame: &super::Frame,
    ctx: &InferCtx,
    hiding: &[&HashSet<String>],
    wanted: Option<&BTreeSet<VarId>>,
    out: &mut BTreeSet<VarId>,
) {
    if frame.open.len() >= INDEXED_FROM {
        frame.index.collect(&frame.open, ctx, hiding, wanted, out);
        return;
    }
    let keep = |var| wanted.is_none_or(|wanted| wanted.contains(&var));
    let hidden = |name: &str| hiding.iter().any(|names| names.contains(name));
    for (name, scheme) in &frame.open {
        if !hidden(name) {
            scheme_free_vars(ctx, scheme, &keep, out);
        }
    }
}

/// A scheme's free variables: those of its type and obligations it does not
/// quantify.
pub(super) fn scheme_free_vars(
    ctx: &InferCtx,
    open: &OpenScheme,
    keep: &dyn Fn(VarId) -> bool,
    out: &mut BTreeSet<VarId>,
) {
    let scheme = &open.scheme;
    #[cfg(test)]
    super::tests::record_environment_visit(scheme);
    let mut scratch = BTreeSet::new();
    let free = if scheme.vars.is_empty() {
        &mut *out
    } else {
        #[cfg(test)]
        super::tests::SCHEME_SCRATCH.with(|count| count.set(count.get() + 1));
        &mut scratch
    };
    for root in &open.roots {
        ctx.free_vars_where(&Type::Var(*root), keep, free);
    }
    for q in &scheme.vars {
        let _ = free.remove(q);
    }
    out.extend(scratch);
}
