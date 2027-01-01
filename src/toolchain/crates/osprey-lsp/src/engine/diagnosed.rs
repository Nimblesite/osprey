//! What the engine says of one document, and when it stops proving more.

use super::OspreyEngine;
use crate::diagnostics;
use crate::model::Report;
use crate::project_cache::Prove;
use crate::server::scope;
use crate::warning_actions::Analysis;
use lspkit::vfs::DocumentUri;
use lspkit_server::{Diagnostic, Severity};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// The longest one proof may take: past it, the advice is not worth the CPU.
const PROOF_LIMIT: Duration = Duration::from_secs(10);

impl OspreyEngine {
    /// A source, a tab or a setting changed: a proof under way answers for a
    /// program that is gone, and the next one waits for quiet.
    pub(crate) fn changed(&self) {
        let _ = self.changes.fetch_add(1, Ordering::SeqCst);
        scope::lock(self).changed();
    }

    /// How many changes the client has reported so far.
    pub(crate) fn changes(&self) -> u64 {
        self.changes.load(Ordering::SeqCst)
    }

    /// `answer` with the test that ends its proof ([LSP-PROOF-IDLE]): after a
    /// change, a cancellation, a shutdown or [`PROOF_LIMIT`].
    pub(super) fn while_current<T>(
        &self,
        cancel: &CancellationToken,
        answer: impl FnOnce(Prove<'_>) -> T,
    ) -> T {
        let (started, seen) = (Instant::now(), self.changes());
        answer(Prove::Until(&|| {
            cancel.is_cancelled()
                || self.shutdown.load(Ordering::SeqCst)
                || self.changes() != seen
                || started.elapsed() >= PROOF_LIMIT
        }))
    }

    fn diagnostic_text(&self, uri: &DocumentUri) -> std::io::Result<String> {
        if let Some(text) = self.vfs.text(uri) {
            return Ok(text);
        }
        match crate::workspace::file_path(uri.as_str()) {
            Some(path) => std::fs::read_to_string(path),
            None => Ok(String::new()),
        }
    }

    /// The diagnostics of `uri`. An open document is owed the redundancy proof; a
    /// closed file the sweep reads from disk gets the cheap advice
    /// ([LSP-MEMORY-RETENTION]).
    pub(super) fn diagnosed(&self, uri: &DocumentUri) -> Vec<Diagnostic> {
        match self.diagnostic_text(uri) {
            Ok(text) if crate::workspace::is_manifest(uri) => self.manifest(uri, &text),
            Ok(text) => self.source(uri, &text),
            Err(error) => vec![Diagnostic::new(
                Severity::Error,
                format!("Cannot read source file: {error}"),
                (0, 0, 0, 1),
            )
            .with_source("osprey")
            .with_code("source-read-error")],
        }
    }

    fn manifest(&self, uri: &DocumentUri, text: &str) -> Vec<Diagnostic> {
        let errors = diagnostics::manifest_errors(text, uri.as_str(), self.encoding());
        scope::lock(self).manifest_checked(uri.as_str(), !errors.is_empty());
        errors
    }

    fn source(&self, uri: &DocumentUri, text: &str) -> Vec<Diagnostic> {
        let open = self.vfs.text(uri).is_some();
        let prove = if open { Prove::Quick } else { Prove::No };
        let analysis = self.analysed(uri, text, prove);
        let mut scope = scope::lock(self);
        scope.adopt(&analysis.owners);
        if analysis.owed {
            scope.owe(uri.as_str());
        }
        drop(scope);
        analysis.diagnostics
    }

    fn analysed(&self, uri: &DocumentUri, text: &str, prove: Prove<'_>) -> Analysis {
        let (path, vfs) = (uri.as_str(), Some(&self.vfs));
        diagnostics::analyze_cached(text, path, self.encoding(), vfs, &self.project_cache, prove)
    }

    /// The diagnostics of an open document, its proof run to the end.
    pub(super) fn proved(&self, uri: &DocumentUri, cancel: &CancellationToken) -> Report {
        let Some(text) = self.vfs.text(uri) else {
            return Report::Unproved;
        };
        let analysis = self.while_current(cancel, |prove| self.analysed(uri, &text, prove));
        if analysis.owed {
            return Report::Unproved;
        }
        Report::Diagnostics(analysis.diagnostics)
    }
}
