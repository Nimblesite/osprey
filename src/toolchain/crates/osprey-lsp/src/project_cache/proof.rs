//! Who pays for the redundant-annotation proof, and until when. It infers the
//! whole program once for each trial, so it never delays a check, never runs
//! for a closed file and judges only the open file's own annotations.
//! Implements [LSP-PROOF-IDLE].

use super::{lock, Checked};
use crate::warning_actions::Warnings;
use osprey_ast::Position;
use osprey_project::AssembledProject;
use osprey_types::{CheckedProgram, RedundantAnnotation, Stop};
use std::path::Path;
use std::sync::Arc;

/// The largest program, in declarations, whose proof is part of its check.
const QUICK: usize = 500;

#[derive(Clone, Copy)]
pub(crate) enum Prove<'a> {
    /// A closed file: the cheap advice alone.
    No,
    /// With the check when the program is small or already proved, else owed.
    Quick,
    /// Now, until the answer is stale or not worth its time.
    Until(Stop<'a>),
}

impl Prove<'_> {
    /// The redundant annotations where `owned` holds; `None` when the proof was
    /// not run to its end, which says nothing about any annotation.
    pub(crate) fn search(
        self,
        checked: &CheckedProgram,
        declarations: usize,
        owned: impl Fn(Option<Position>) -> bool,
        contract: &dyn Fn(&str) -> bool,
    ) -> Option<Vec<RedundantAnnotation>> {
        let stop: Stop<'_> = match self {
            Self::Quick if declarations <= QUICK => &|| false,
            Self::Until(stop) => stop,
            Self::No | Self::Quick => return None,
        };
        #[cfg(test)]
        SEARCHES.with(|searches| searches.set(searches.get() + 1));
        checked.redundant_annotation_sites_until(owned, contract, stop)
    }

    pub(crate) fn wanted(self) -> bool {
        !matches!(self, Self::No)
    }
}

#[cfg(test)]
std::thread_local! {
    /// How many proofs this thread began.
    pub(crate) static SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Checked {
    /// The project's warnings for its source `file`, proved as `prove` allows.
    /// A finished proof is kept for the next question about the file.
    pub(crate) fn warnings_in(
        &self,
        project: &AssembledProject,
        file: &Path,
        prove: Prove<'_>,
    ) -> Warnings {
        let Some(checked) = self.program.as_ref().filter(|_| prove.wanted()) else {
            return self.warnings.clone();
        };
        let redundant = self.redundant_in(file, || self.prove_file(project, checked, file, prove));
        let callbacks = self.callbacks_of(checked);
        Warnings {
            owed: redundant.is_none(),
            redundant: redundant.unwrap_or_default(),
            callbacks,
            ..self.warnings.clone()
        }
    }

    fn callbacks_of(&self, checked: &CheckedProgram) -> Arc<[osprey_types::TypeWarning]> {
        Arc::clone(
            self.callbacks
                .get_or_init(|| checked.redundant_callbacks().into()),
        )
    }

    fn prove_file(
        &self,
        project: &AssembledProject,
        checked: &CheckedProgram,
        file: &Path,
        prove: Prove<'_>,
    ) -> Option<Vec<RedundantAnnotation>> {
        let own = project
            .sources
            .iter()
            .find(|source| crate::workspace::same_path(&source.path, file));
        let owned = |at: Option<Position>| {
            at.and_then(|at| project.source_at_line(at.line))
                .zip(own)
                .is_some_and(|((a, _), b)| std::ptr::eq(a, b))
        };
        let contract = |symbol: &str| project.exported_member(symbol);
        prove.search(checked, self.declarations, owned, &contract)
    }

    /// The redundant annotations of `file`: the proof kept for it, or `prove`'s.
    fn redundant_in(
        &self,
        file: &Path,
        prove: impl FnOnce() -> Option<Vec<RedundantAnnotation>>,
    ) -> Option<Arc<[RedundantAnnotation]>> {
        let known = lock(&self.proofs).get(file).cloned();
        known.or_else(|| {
            let found: Arc<[_]> = prove()?.into();
            drop(lock(&self.proofs).insert(file.to_path_buf(), Arc::clone(&found)));
            Some(found)
        })
    }
}
