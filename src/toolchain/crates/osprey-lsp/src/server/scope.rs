//! Workspace diagnostic discovery and live scope changes [LSP-DIAGNOSTICS-SCOPE],
//! less the files `osprey.diagnostics.exclude` names [LSP-DIAGNOSTICS-EXCLUDE].

use super::{publish, OspreyEngine};
use crate::workspace::file_path;
use files::{discover, repository, resolve_root, unignored};
use lspkit::vfs::DocumentUri;
use lspkit::EngineApi;
use lspkit_server::diagnostics::DiagnosticsBatch;
use lspkit_server::DiagnosticsBus;
use serde_json::Value;
use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{MutexGuard, PoisonError};
use std::time::{Duration, Instant};

mod allowance;
mod burst;
mod files;

#[derive(Debug, Default)]
pub(crate) struct Scope {
    folders: Vec<PathBuf>,
    diagnostics: Value,
    /// The `osprey.analysis` settings ([LSP-ANALYSIS-SCOPE]).
    analysis: Value,
    open: BTreeSet<String>,
    published: BTreeSet<String>,
    /// Sources outside the sweep that own another file's load errors (#475).
    owners: BTreeSet<String>,
    /// Manifests whose latest check found an error.
    broken: BTreeSet<String>,
    /// Edited documents (checked with their siblings) and those siblings,
    /// checked before the sweep.
    urgent: VecDeque<(String, bool)>,
    /// Closed documents the sweep still has to check; requests go first.
    pending: VecDeque<String>,
    /// Documents a watched change affects, until its burst settles.
    burst: burst::Burst,
    /// Open documents whose proof is still to be run, once nothing else is.
    proofs: VecDeque<String>,
    changed: Option<Instant>,
    allowance: allowance::Allowance,
    in_flight: usize,
    progress: bool,
}

/// How long nothing may change before a proof starts [LSP-PROOF-IDLE].
const QUIET: Duration = Duration::from_secs(2);

/// What the sweep does next with a document.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Task {
    /// The author edited it: check it, then its siblings when set.
    Edited(bool),
    /// Another program changed it or its project, or nobody opened it.
    Background,
    /// Run the proof it is owed.
    Proof,
}

pub(crate) fn lock(engine: &OspreyEngine) -> MutexGuard<'_, Scope> {
    engine.scope.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The folder paths the entries of `folders` name.
fn folder_paths(folders: &Value) -> impl Iterator<Item = PathBuf> + '_ {
    folders
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|folder| folder["uri"].as_str().and_then(file_path))
}

/// The strings `value` holds when it holds an array.
fn strings(value: Option<&Value>) -> impl Iterator<Item = &str> {
    value
        .into_iter()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(Value::as_str)
}

impl Scope {
    pub(super) fn initialize(&mut self, params: &Value) {
        self.folders = folder_paths(&params["workspaceFolders"]).collect();
        if self.folders.is_empty() {
            self.folders
                .extend(params["rootUri"].as_str().and_then(file_path));
        }
        self.progress = params
            .pointer("/capabilities/window/workDoneProgress")
            .and_then(Value::as_bool)
            == Some(true);
        self.configure(&params["initializationOptions"]);
    }

    /// Whether the client shows work-done progress for the sweep.
    pub(super) fn reports_progress(&self) -> bool {
        self.progress
    }

    /// How many queued documents are left to check, counting the one being
    /// checked.
    pub(super) fn sweep_left(&self) -> usize {
        self.urgent.len() + self.pending.len() + self.burst.len() + self.in_flight
    }

    /// Check `uri` off the request path, ahead of the repository sweep, then
    /// its siblings when `siblings` is set.
    pub(super) fn queue_now(&mut self, uri: &str, siblings: bool) {
        if self.covers(uri) && !self.urgent.iter().any(|(queued, _)| queued == uri) {
            self.remember(uri);
            self.urgent.push_back((uri.into(), siblings));
        }
    }

    /// Check a sibling of an edited document: now while it is open, else once
    /// the edits pause, as work nobody waits for. A library's file belongs to
    /// every project that lists it, and one keystroke checked them all (#1030).
    fn queue_sibling(&mut self, uri: &str) {
        if self.open.contains(uri) {
            self.queue_now(uri, false);
        } else if self.covers(uri) {
            self.remember(uri);
            self.burst.hold([uri.to_owned()], Instant::now());
        }
    }

    /// The next document and what to do with it: edited ones first, then open
    /// ones, the repository and, once nothing is left to check, a proof.
    pub(super) fn next_swept(&mut self) -> Option<(DocumentUri, Task)> {
        let now = Instant::now();
        for uri in self.burst.settled(now) {
            if self.pending.contains(&uri) {
                continue;
            }
            if self.open.contains(&uri) {
                self.pending.push_front(uri);
            } else {
                self.pending.push_back(uri);
            }
        }
        let next = self.urgent.pop_front();
        let next = next.map(|(uri, siblings)| (uri, Task::Edited(siblings)));
        let next = next.or_else(|| self.next_unasked(now));
        next.map(|(uri, task)| (DocumentUri::new(uri), task))
    }

    fn next_unasked(&mut self, now: Instant) -> Option<(String, Task)> {
        if self.allowance.due(now).is_some() {
            return None;
        }
        if let Some(uri) = self.pending.pop_front() {
            return Some((uri, Task::Background));
        }
        let quiet = self.burst.len() == 0 && self.proofs_due().is_none_or(|due| due <= now);
        let next = quiet.then(|| self.proofs.pop_front()).flatten()?;
        Some((next, Task::Proof))
    }

    fn proofs_due(&self) -> Option<Instant> {
        self.changed.map(|changed| changed + QUIET)
    }

    /// When work that waits is due: the latest burst of changes, and what the
    /// allowance or the quiet before a proof holds back.
    pub(super) fn settles(&self) -> Option<Instant> {
        let now = Instant::now();
        let paid = self.allowance.due(now).unwrap_or(now);
        let held = if !self.pending.is_empty() {
            Some(paid)
        } else if self.proofs.is_empty() {
            None
        } else {
            Some(self.proofs_due().map_or(paid, |due| due.max(paid)))
        };
        self.burst.due().into_iter().chain(held).min()
    }

    /// Record a change: a proof waits until none follows it.
    pub(crate) fn changed(&mut self) {
        self.changed = Some(Instant::now());
    }

    /// Queue the proof the open document `uri` is owed.
    pub(crate) fn owe(&mut self, uri: &str) {
        if self.open.contains(uri) && !self.proofs.iter().any(|queued| queued == uri) {
            self.proofs.push_back(uri.into());
        }
    }

    /// Count unasked work against the allowance [LSP-IDLE-CPU].
    pub(super) fn spent(&mut self, spent: Duration) {
        self.allowance.spend(spent, Instant::now());
    }

    pub(super) fn begin_swept(&mut self) {
        self.in_flight += 1;
    }

    /// Whether `uri` is still in scope for publishing its swept diagnostics,
    /// without marking the sweep finished yet so `sweep_left()` stays non-zero
    /// until `publishDiagnostics` has been written to the wire (#471).
    pub(super) fn still_swept(&self, uri: &str) -> bool {
        self.covers(uri) && self.published.contains(uri)
    }

    /// Mark one swept document complete after its diagnostics have been published.
    pub(super) fn finish_swept(&mut self) {
        self.in_flight = self.in_flight.saturating_sub(1);
    }

    pub(super) fn configure(&mut self, settings: &Value) {
        let osprey = settings.get("osprey").unwrap_or(settings);
        let section = |name: &str| osprey.get(name).cloned().unwrap_or(Value::Null);
        self.diagnostics = section("diagnostics");
        self.analysis = section("analysis");
    }

    /// Whether displayed types are inferred from the whole project and its
    /// packages (the default) or from each file alone
    /// (`osprey.analysis.scope = "file"`). Implements [LSP-ANALYSIS-SCOPE].
    pub(crate) fn whole_project(&self) -> bool {
        self.analysis.get("scope").and_then(Value::as_str) != Some("file")
    }

    pub(super) fn folders_changed(&mut self, event: &Value) {
        for removed in event["removed"].as_array().into_iter().flatten() {
            if let Some(path) = removed["uri"].as_str().and_then(file_path) {
                self.folders.retain(|folder| *folder != path);
            }
        }
        self.folders.extend(folder_paths(&event["added"]));
        self.folders.sort();
        self.folders.dedup();
    }

    pub(super) fn opened(&mut self, uri: &str, opened: bool) {
        if opened {
            let _ = self.open.insert(uri.into());
        } else {
            let _ = self.open.remove(uri);
            self.proofs.retain(|queued| queued != uri);
        }
    }

    fn roots(&self) -> Vec<PathBuf> {
        match self.diagnostics.get("scope").and_then(Value::as_str) {
            Some("openFiles") => Vec::new(),
            Some("roots") => strings(self.diagnostics.get("roots"))
                .flat_map(|root| resolve_root(root, &self.folders))
                .collect(),
            _ => self
                .folders
                .iter()
                .map(|folder| repository(folder))
                .collect(),
        }
    }

    fn documents(&self) -> BTreeSet<String> {
        if !self.enabled() {
            return BTreeSet::new();
        }
        let mut documents = self.open.clone();
        documents.extend(
            self.owners
                .iter()
                .filter(|uri| file_path(uri).is_some_and(|path| path.is_file()))
                .cloned(),
        );
        for root in self.roots() {
            let unignored = unignored(&root);
            discover(&root, unignored.as_ref(), &mut documents);
        }
        documents.retain(|uri| !self.excludes(uri));
        documents
    }

    /// Queue the documents to re-check; returns the open ones to publish now
    /// and those that left the scope.
    fn rescanned(&mut self, affected: Option<&BTreeSet<String>>) -> (Vec<String>, Vec<String>) {
        let documents = self.documents();
        let removed = self.published.difference(&documents).cloned().collect();
        let (mut open, closed) = documents
            .iter()
            .filter(|uri| {
                affected.is_none_or(|set| set.contains(*uri) || !self.published.contains(*uri))
            })
            .cloned()
            .partition::<Vec<_>, _>(|uri| self.open.contains(uri));
        if affected.is_some() {
            self.burst.retain(|uri| documents.contains(uri));
            self.pending
                .retain(|uri| documents.contains(uri) && closed.binary_search(uri).is_err());
            self.burst
                .hold(open.drain(..).chain(closed), Instant::now());
        } else {
            self.burst = burst::Burst::default();
            self.pending = closed.into();
        }
        self.published = documents;
        (open, removed)
    }

    /// Publish the sources that own a project's load errors where they are,
    /// since the files they block no longer repeat them [LSP-DIAGNOSTICS].
    pub(crate) fn adopt(&mut self, owners: &[PathBuf]) {
        for uri in owners
            .iter()
            .filter_map(|owner| crate::workspace::uri_of(owner))
        {
            if !self.published.contains(&uri) && self.owners.insert(uri.clone()) {
                self.queue_now(&uri, false);
            }
        }
    }

    /// Record whether the manifest at `uri` has an error.
    pub(crate) fn manifest_checked(&mut self, uri: &str, broken: bool) {
        if broken {
            let _ = self.broken.insert(uri.into());
        } else {
            let _ = self.broken.remove(uri);
        }
    }

    pub(super) fn remember(&mut self, uri: &str) {
        let _ = self.published.insert(uri.into());
    }

    pub(super) fn tracked(&self) -> Vec<DocumentUri> {
        self.published.iter().map(DocumentUri::new).collect()
    }

    fn enabled(&self) -> bool {
        self.diagnostics.get("enabled").and_then(Value::as_bool) != Some(false)
    }

    /// Whether `uri` gets diagnostics: they are enabled and no exclude glob
    /// matches it. The CLI never reads this setting: `osprey <file> --check`
    /// still reports every error.
    pub(super) fn covers(&self, uri: &str) -> bool {
        self.enabled() && !self.excludes(uri) && manifest_allows(uri)
    }

    /// Exclude globs match the absolute path or the path under a workspace
    /// folder; `**` spans folders, `*` and `?` stay within one.
    fn excludes(&self, uri: &str) -> bool {
        let Some(path) = file_path(uri) else {
            return false;
        };
        let candidates = std::iter::once(path.as_path())
            .chain(
                self.folders
                    .iter()
                    .filter_map(|folder| path.strip_prefix(folder).ok()),
            )
            .map(segments)
            .collect::<Vec<_>>();
        self.exclude_globs().iter().any(|glob| {
            let glob = glob
                .split('/')
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>();
            candidates.iter().any(|path| glob_match(&glob, path))
        })
    }

    fn exclude_globs(&self) -> Vec<&str> {
        strings(self.diagnostics.get("exclude")).collect()
    }
}

fn segments(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|part| match part {
            std::path::Component::Normal(name) => name.to_str().map(String::from),
            _ => None,
        })
        .collect()
}

fn glob_match(glob: &[&str], path: &[String]) -> bool {
    match glob.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len())
            .filter_map(|skip| path.get(skip..))
            .any(|tail| glob_match(rest, tail)),
        Some((part, rest)) => path.split_first().is_some_and(|(name, tail)| {
            wildcard(part.as_bytes(), name.as_bytes()) && glob_match(rest, tail)
        }),
    }
}

fn wildcard(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern.split_first(), name.split_first()) {
        (None, _) => name.is_empty(),
        (Some((b'*', rest)), _) => (0..=name.len())
            .filter_map(|skip| name.get(skip..))
            .any(|tail| wildcard(rest, tail)),
        (Some((b'?', rest)), Some((_, tail))) => wildcard(rest, tail),
        (Some((expected, rest)), Some((actual, tail))) => {
            expected == actual && wildcard(rest, tail)
        }
        (Some(_), None) => false,
    }
}

/// Clear documents that left the scope, re-check the open ones now, and queue
/// every closed one for the sweep the work queue runs between requests.
pub(super) async fn refresh(engine: &OspreyEngine, bus: &DiagnosticsBus) {
    rescan(engine, bus, None).await;
}

/// After a watched change or a tab close, re-check only new documents and those
/// `changed` can affect: restarting the whole sweep on every save kept an idle
/// server at 100% CPU (#384).
pub(super) async fn rescope(
    engine: &OspreyEngine,
    bus: &DiagnosticsBus,
    changed: &[DocumentUri],
    deleted: bool,
) {
    let affected = siblings(engine, changed, deleted)
        .iter()
        .chain(changed)
        .map(|doc| doc.as_str().to_string())
        .collect();
    rescan(engine, bus, Some(affected)).await;
}

/// Clear what left the scope and re-check the rest: every document now, or with
/// `affected` only those and the newly discovered, once their burst of changes
/// settles, keeping the sweep already queued.
async fn rescan(engine: &OspreyEngine, bus: &DiagnosticsBus, affected: Option<BTreeSet<String>>) {
    let (open, removed) = lock(engine).rescanned(affected.as_ref());
    for uri in removed {
        bus.publish(DiagnosticsBatch::new(
            DocumentUri::new(uri),
            engine.generation(),
            Vec::new(),
        ))
        .await;
    }
    for uri in open {
        publish(engine, bus, DocumentUri::new(uri)).await;
    }
}

/// An open or change marks the buffer live and queues its diagnostics
/// [LSP-DIAGNOSTICS].
pub(super) fn document_edited(engine: &OspreyEngine, doc: &DocumentUri) {
    engine.project_cache.opened(doc.as_str(), true);
    lock(engine).opened(doc.as_str(), true);
    lock(engine).queue_now(doc.as_str(), true);
}

pub(super) fn queue_siblings(engine: &OspreyEngine, changed: &DocumentUri) {
    for doc in siblings(engine, std::slice::from_ref(changed), false) {
        lock(engine).queue_sibling(doc.as_str());
    }
}

/// A closed buffer's siblings fall back to the saved file: republish them
/// before the scope refresh clears what left it.
pub(super) async fn publish_siblings(
    engine: &OspreyEngine,
    bus: &DiagnosticsBus,
    changed: &DocumentUri,
) {
    for doc in siblings(engine, std::slice::from_ref(changed), false) {
        publish(engine, bus, doc).await;
    }
}

/// The other diagnostic documents a change to `changed` can affect: a manifest
/// only when it is broken or a file was `deleted`, since nothing an edit or a
/// new file does can break a healthy one.
fn siblings(engine: &OspreyEngine, changed: &[DocumentUri], deleted: bool) -> Vec<DocumentUri> {
    let (mut docs, broken) = {
        let scope = lock(engine);
        (scope.tracked(), scope.broken.clone())
    };
    docs.extend(engine.project_cache.documents());
    docs.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    docs.dedup();
    let mut docs = engine.project_cache.affected(docs, changed);
    docs.retain(|doc| {
        let rechecked =
            deleted || broken.contains(doc.as_str()) || !crate::workspace::is_manifest(doc);
        rechecked && !changed.contains(doc)
    });
    docs
}

/// A project can switch its own diagnostics off with `[analysis]
/// diagnostics = false` in its `osprey.toml` ([LSP-DIAGNOSTICS-MANIFEST]).
fn manifest_allows(uri: &str) -> bool {
    file_path(uri).is_none_or(|path| osprey_project::ProjectConfig::diagnostics_enabled(&path))
}
