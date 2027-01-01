//! Exact oracle reuse within one immutable annotation-diagnostic invocation.
use std::{
    collections::HashMap,
    sync::atomic::{AtomicBool, Ordering},
    sync::{Arc, Mutex, OnceLock},
};

use osprey_ast::Program;

use super::{Snapshot, Tried};
use crate::check::{Stop, Trial};
use crate::redundant_sites::Site;
use crate::redundant_slice::{cut, Slicer};

type Cuts = HashMap<Vec<Vec<usize>>, Arc<OnceLock<Option<Snapshot>>>>;

type Verdicts<T> = HashMap<Vec<usize>, Arc<OnceLock<T>>>;

/// Exact reuse for one immutable program and one kind of proof.
pub(super) struct ErasureMemo<T> {
    entries: Mutex<Verdicts<T>>,
    limit: usize,
}

impl<T: Clone> ErasureMemo<T> {
    pub(super) fn new(limit: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            limit,
        }
    }

    pub(super) fn compute(&self, members: &[usize], solve: impl FnOnce() -> T) -> T {
        match self.entry(members) {
            Some(verdict) => verdict.get_or_init(solve).clone(),
            None => solve(),
        }
    }

    // Distinct proofs can run in parallel after the map lock is released.
    fn entry(&self, members: &[usize]) -> Option<Arc<OnceLock<T>>> {
        let mut entries = self.entries.lock().ok()?;
        if let Some(verdict) = entries.get(members) {
            return Some(Arc::clone(verdict));
        }
        (entries.len() < self.limit)
            .then(|| Arc::clone(entries.entry(members.to_vec()).or_default()))
    }
}

/// The part of one candidate a proof infers (#467).
pub(super) struct Slice {
    /// The kept declarations, which name this cut.
    pub(super) key: Vec<Vec<usize>>,
    /// The cut of the unerased program.
    pub(super) original: Program,
    /// The cut of the candidate.
    pub(super) part: Program,
}

pub(super) struct Proofs<'a> {
    program: &'a Program,
    baseline: OnceLock<Option<Snapshot>>,
    #[cfg(test)]
    baseline_override: Option<&'a Snapshot>,
    verdicts: ErasureMemo<bool>,
    slicer: OnceLock<Slicer>,
    /// Each cut's own baseline, kept only when it agrees with the whole program's.
    cuts: Mutex<Cuts>,
    stop: Option<Stop<'a>>,
    /// Set for good by the first `true` of `stop`: no verdict after it counts.
    stopped: AtomicBool,
}

// Each proof owns a complete AST and inference state. Bound their simultaneous
// working sets independently of the source-order search window.
const MAX_PROOF_WORKERS: usize = 4;

impl<'a> Proofs<'a> {
    #[cfg(test)]
    pub(super) fn new(program: &'a Program, baseline: &'a Snapshot) -> Self {
        Self {
            baseline_override: Some(baseline),
            ..Self::over(program, None, None)
        }
    }

    /// Proofs over `program`, whose published `baseline` a caller may already have.
    pub(super) fn over(
        program: &'a Program,
        baseline: Option<Snapshot>,
        stop: Option<Stop<'a>>,
    ) -> Self {
        Self {
            program,
            baseline: baseline.map_or_else(OnceLock::new, |known| OnceLock::from(Some(known))),
            #[cfg(test)]
            baseline_override: None,
            verdicts: ErasureMemo::new(usize::MAX),
            slicer: OnceLock::new(),
            cuts: Mutex::default(),
            stop,
            stopped: AtomicBool::new(false),
        }
    }

    pub(super) fn stopped(&self) -> bool {
        if !self.stopped.load(Ordering::Relaxed) && self.stop.is_some_and(|stop| stop()) {
            self.stopped.store(true, Ordering::Relaxed);
        }
        self.stopped.load(Ordering::Relaxed)
    }

    /// The solved types without the effect proof, or the errors that stopped them.
    pub(super) fn tried(
        &self,
        program: &Program,
        probe: Option<(&str, &crate::ty::Type)>,
    ) -> Result<Option<Tried>, Vec<crate::TypeError>> {
        if self.stopped() {
            return Err(Vec::new());
        }
        super::tried(
            program,
            Trial {
                probe,
                stop: Some(&|| self.stopped()),
            },
        )
    }

    pub(super) fn published(&self, program: &Program) -> Option<Snapshot> {
        if self.stopped() {
            return None;
        }
        super::solved(
            program,
            Trial {
                probe: None,
                stop: Some(&|| self.stopped()),
            },
        )
    }

    /// Run `judge` on up to [`MAX_PROOF_WORKERS`] threads for `jobs` jobs; a
    /// search that can be stopped runs beside an editor, on this thread alone.
    pub(super) fn share(&self, jobs: usize, judge: impl Fn() + Sync) {
        let workers = super::judges().min(MAX_PROOF_WORKERS).min(jobs);
        if self.stop.is_some() || workers <= 1 {
            return judge();
        }
        std::thread::scope(|scope| {
            for _ in 0..workers {
                drop(scope.spawn(&judge));
            }
        });
    }

    pub(super) fn precomputed_baseline(&self) -> Option<&Snapshot> {
        #[cfg(test)]
        if self.baseline_override.is_some() {
            return self.baseline_override;
        }
        self.baseline.get().and_then(Option::as_ref)
    }

    /// An empty trial result needs no effect proof. Every warning still compares
    /// the exact published baseline and candidate, including effect refinement.
    pub(super) fn baseline(&self) -> Option<&Snapshot> {
        #[cfg(test)]
        if self.baseline_override.is_some() {
            return self.baseline_override;
        }
        self.baseline
            .get_or_init(|| self.published(self.program))
            .as_ref()
    }

    pub(super) fn program(&self) -> &'a Program {
        self.program
    }

    pub(super) fn keeps(&self, written: &[Site], chosen: &[usize]) -> bool {
        let members = member_key(written, chosen);
        self.verdicts.compute(&members, || {
            self.baseline()
                .is_some_and(|baseline| super::preserves(self, baseline, &members))
        })
    }

    /// Cut `self.program` to only the declarations needed for `members` and
    /// erase `erasing` on those kept declarations alone ([ANALYZER-PERF-SCC]).
    pub(super) fn cut_and_erase(
        &self,
        members: &[usize],
        erasing: &std::collections::BTreeSet<usize>,
    ) -> Option<Program> {
        self.slicer
            .get_or_init(|| Slicer::of(self.program))
            .cut_and_erase(self.program, members, erasing)
    }

    /// The part of the program, and of `candidate`, that a proof erasing
    /// `members` infers; `None` when it must infer the whole program (#467).
    pub(super) fn cut_of(&self, members: &[usize], candidate: &Program) -> Option<Slice> {
        let kept = self
            .slicer
            .get_or_init(|| Slicer::of(self.program))
            .keeps(members)?;
        let mut key: Vec<Vec<usize>> = kept.iter().cloned().collect();
        key.sort_unstable();
        Some(Slice {
            part: cut(candidate, &kept),
            original: cut(self.program, &kept),
            key,
        })
    }

    /// The cut's own published baseline, when it agrees with the whole
    /// program's, with the cut candidate.
    pub(super) fn sliced(
        &self,
        members: &[usize],
        candidate: &Program,
    ) -> Option<(Arc<OnceLock<Option<Snapshot>>>, Program)> {
        let slice = self.cut_of(members, candidate)?;
        let whole = self.baseline()?;
        let base = Arc::clone(self.cuts.lock().ok()?.entry(slice.key).or_default());
        let agrees = base
            .get_or_init(|| {
                #[cfg(test)]
                super::cost_tests::CUT_BASELINE.with(|cut| cut.set(true));
                let part = self.published(&slice.original);
                #[cfg(test)]
                super::cost_tests::CUT_BASELINE.with(|cut| cut.set(false));
                part.filter(|part| super::agrees(&part.types, &whole.types))
            })
            .is_some();
        agrees.then_some((base, slice.part))
    }
}

// Site subsets are reindexed during prefiltering; only original member IDs
// identify the erased program. Exact vector equality also guards hash collisions.
pub(super) fn member_key(written: &[Site], chosen: &[usize]) -> Vec<usize> {
    let mut members: Vec<_> = chosen
        .iter()
        .filter_map(|index| written.get(*index))
        .flat_map(|site| site.members.iter().copied())
        .collect();
    members.sort_unstable();
    members.dedup();
    members
}
