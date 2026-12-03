//! An index over one frame's possibly-open schemes, so asking which variables
//! the environment still holds does not walk every scheme.
//!
//! A program whose signatures are not written (every redundant-annotation
//! trial, [TYPE-ANNOTATION-REDUNDANT]) keeps each unchecked function's
//! signature open, and each generalization asked all of them. A scheme whose
//! roots are all unbound holds exactly those roots, which the index answers by
//! lookup. Only a scheme with a bound root is walked, and the context's log of
//! bindings says which those are without visiting the rest.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{OpenScheme, TypeEnv};
use crate::ctx::{CtxId, InferCtx};
use crate::ty::Type;
use crate::ty::VarId;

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
struct Built {
    ctx: CtxId,
    /// How much of the context's binding log this index has read.
    synced: usize,
    /// Each syntactic root and the schemes that name it.
    roots: HashMap<VarId, Vec<Arc<OpenScheme>>>,
    /// Schemes added since the last question; their roots may already be bound.
    added: Vec<Arc<OpenScheme>>,
    /// Schemes with a bound root, which have to be walked.
    walked: HashMap<usize, Arc<OpenScheme>>,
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

    /// The frame bound `scheme`.
    pub(super) fn add(&mut self, scheme: &Arc<OpenScheme>) {
        if let Some(built) = self.built() {
            built.index(scheme);
            built.added.push(Arc::clone(scheme));
        }
    }

    /// The frame dropped `scheme`.
    pub(super) fn remove(&mut self, scheme: &Arc<OpenScheme>) {
        let Some(built) = self.built() else {
            return;
        };
        for root in &scheme.roots {
            if let Some(named) = built.roots.get_mut(root) {
                named.retain(|other| !Arc::ptr_eq(other, scheme));
            }
        }
        drop(built.walked.remove(&key(scheme)));
        built.added.retain(|other| !Arc::ptr_eq(other, scheme));
    }

    /// Add to `out` the free variables of `open`'s schemes, only those in
    /// `wanted` when it is given.
    pub(super) fn collect(
        &self,
        open: &Schemes,
        ctx: &InferCtx,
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
        built.collect(ctx, wanted, out);
        drop(guard);
    }
}

impl Built {
    fn new(open: &Schemes, ctx: CtxId, synced: usize) -> Self {
        let mut built = Built {
            ctx,
            synced,
            roots: HashMap::new(),
            added: open.values().cloned().collect(),
            walked: HashMap::new(),
        };
        for scheme in open.values() {
            built.index(scheme);
        }
        built
    }

    fn index(&mut self, scheme: &Arc<OpenScheme>) {
        for root in &scheme.roots {
            self.roots
                .entry(*root)
                .or_default()
                .push(Arc::clone(scheme));
        }
    }

    /// Mark for walking every scheme a binding made since the last question reached.
    fn sync(&mut self, ctx: &InferCtx, log: &[VarId]) {
        for scheme in std::mem::take(&mut self.added) {
            if must_walk(ctx, &scheme) {
                drop(self.walked.insert(key(&scheme), scheme));
            }
        }
        for bound in log.get(self.synced..).unwrap_or_default() {
            for scheme in self.roots.get(bound).into_iter().flatten() {
                drop(self.walked.insert(key(scheme), Arc::clone(scheme)));
            }
        }
        self.synced = log.len();
    }

    fn collect(&self, ctx: &InferCtx, wanted: Option<&BTreeSet<VarId>>, out: &mut BTreeSet<VarId>) {
        let keep = |var| wanted.is_none_or(|wanted| wanted.contains(&var));
        for scheme in self.walked.values() {
            scheme_free_vars(ctx, scheme, &keep, out);
        }
        let held = |var: &VarId| {
            !ctx.is_bound(*var) && self.roots.get(var).is_some_and(|named| !named.is_empty())
        };
        match wanted {
            Some(wanted) => out.extend(wanted.iter().copied().filter(|var| held(var))),
            None => out.extend(self.roots.keys().copied().filter(|var| held(var))),
        }
    }
}

/// A scheme with a bound root holds whatever that binding names. Tests watch
/// scans through a witness scheme, which is therefore always walked.
fn must_walk(ctx: &InferCtx, scheme: &OpenScheme) -> bool {
    #[cfg(test)]
    if super::is_witness(&scheme.scheme) {
        return true;
    }
    scheme.roots.iter().any(|root| ctx.is_bound(*root))
}

impl TypeEnv {
    /// [`TypeEnv::free_vars`], only those in `wanted` when it is given: what
    /// generalizing one type asks. A frame with many open schemes answers from
    /// its index unless an inner scope hides one of them.
    pub(crate) fn free_vars_among(
        &self,
        ctx: &InferCtx,
        wanted: Option<&BTreeSet<VarId>>,
    ) -> BTreeSet<VarId> {
        let keep = |var| wanted.is_none_or(|wanted| wanted.contains(&var));
        let mut out = BTreeSet::new();
        // Everything a frame hides stays hidden for the frames outside it —
        // including names it binds to a closed scheme, which would otherwise
        // let an outer open binding of the same name through. The sets are
        // consulted in place: the top level's grows with the program.
        let mut hiding: Vec<&HashSet<String>> = Vec::new();
        for frame in self.frames() {
            let hidden = |name: &str| hiding.iter().any(|names| names.contains(name));
            if frame.open.len() >= INDEXED_FROM && !hides_any(&hiding, &frame.open) {
                frame.index.collect(&frame.open, ctx, wanted, &mut out);
            } else {
                for (name, scheme) in &frame.open {
                    if !hidden(name) {
                        scheme_free_vars(ctx, scheme, &keep, &mut out);
                    }
                }
            }
            if !frame.shadows_open.is_empty() {
                hiding.push(&frame.shadows_open);
            }
        }
        out
    }
}

/// Whether any name in `hiding` is one of `open`'s, probing from the smaller side.
fn hides_any<T>(hiding: &[&HashSet<String>], open: &HashMap<String, T>) -> bool {
    let hidden: usize = hiding.iter().map(|names| names.len()).sum();
    if open.len() <= hidden {
        open.keys()
            .any(|name| hiding.iter().any(|names| names.contains(name)))
    } else {
        hiding
            .iter()
            .copied()
            .flatten()
            .any(|name| open.contains_key(name))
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
