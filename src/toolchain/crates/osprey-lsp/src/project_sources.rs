//! Incremental syntax snapshots shared by diagnostics and editor features.
//! Implements [LSP-WORKSPACE] and [LSP-PROJECT-BATCH].

use crate::memberships::{Membership, Memberships};
use crate::workspace::{
    file_path, including_roots, lexical, names, project_root, project_roots, same_path, uri_of,
    Sibling,
};
use lspkit::vfs::{DocumentUri, Vfs};
use osprey_project::paths::canonical_or_given;
use osprey_project::{ProjectConfig, ProjectError, SourceFile};
use osprey_syntax::Flavor;
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One file's syntax, shared by every project that lists it: a sweep loads a
/// project once for each of its files, and copying every tree each time was
/// most of what it cost (#1030).
type Parse = Result<Arc<SourceFile>, Vec<ProjectError>>;
/// The text of each source of a batch.
type Texts = Vec<(PathBuf, String)>;

#[derive(Debug, Clone)]
struct Parsed {
    /// Kept only when parsing failed (an `Ok` result holds `SourceFile::source`).
    failed_text: Option<String>,
    configured: Option<Flavor>,
    result: Parse,
}

#[derive(Debug)]
pub(crate) struct Sources {
    pub(crate) root: PathBuf,
    pub(crate) config: ProjectConfig,
    pub(crate) files: Vec<Arc<SourceFile>>,
    /// The files of the other projects that include the document: siblings
    /// for editor features, never assembled with this project's own.
    neighbours: Vec<Arc<SourceFile>>,
    pub(crate) errors: Vec<ProjectError>,
    pub(crate) incomplete: bool,
}

impl Sources {
    /// Use declarations parsed before a missing field or pattern in the live buffer.
    pub(super) fn recover_current(&mut self, uri: &str, text: &str) {
        let Some(path) =
            file_path(uri).filter(|path| self.config.contains_source(&self.root, path))
        else {
            return;
        };
        let own = names(&path);
        let current = self.files.iter_mut().find(|file| own(&file.path));
        if current.as_ref().is_some_and(|file| file.source == text) {
            return;
        }
        let Ok(flavor) = osprey_syntax::resolve_flavor(self.config.flavor, uri, text) else {
            return;
        };
        let program = osprey_syntax::parse_program_with_flavor(text, flavor).program;
        let recovered = Arc::new(SourceFile {
            path,
            source: text.to_owned(),
            program,
            flavor,
            discipline: None,
        });
        if let Some(file) = current {
            *file = recovered;
        } else {
            self.files.push(recovered);
        }
    }

    fn new(root: &Path, config: ProjectConfig) -> Self {
        Self {
            root: root.to_path_buf(),
            config,
            files: Vec::new(),
            neighbours: Vec::new(),
            errors: Vec::new(),
            incomplete: false,
        }
    }

    /// Take another project's files as neighbours, skipping files already
    /// present. Assembling them with this project's would declare a shared
    /// file twice and give the program two entries.
    /// Each path resolves once: comparing every pair with `same_path` cost two
    /// `realpath` calls per pair, quadratic in a repository of projects.
    fn adopt(&mut self, other: Sources) {
        let mut known: HashSet<PathBuf> = self
            .everyone()
            .map(|file| canonical_or_given(&file.path))
            .collect();
        for file in other.files {
            if known.insert(canonical_or_given(&file.path)) {
                self.neighbours.push(file);
            }
        }
        self.incomplete |= other.incomplete;
    }

    fn everyone(&self) -> impl Iterator<Item = &Arc<SourceFile>> {
        self.files.iter().chain(&self.neighbours)
    }

    pub(crate) fn view(&self, uri: &str) -> crate::workspace::View {
        let Some(path) =
            file_path(uri).filter(|path| self.config.contains_source(&self.root, path))
        else {
            return crate::workspace::View::default();
        };
        let own = names(&path);
        let current = self.files.iter().find(|file| own(&file.path)).cloned();
        let siblings = self
            .everyone()
            .filter(|other| !own(&other.path))
            .filter_map(sibling)
            .collect();
        crate::workspace::View {
            siblings,
            current,
            configured: self.config.flavor,
            checked: None,
        }
    }
}

/// Closed projects whose syntax and analysis outlive the next project loaded.
/// The diagnostics sweep visits every project of the repository in turn, so
/// keeping them all pinned an idle server's memory to the repository's size.
const RECENT_PROJECTS: usize = 4;

#[derive(Debug, Default)]
pub(crate) struct SourceCache {
    disk: BTreeMap<PathBuf, Parsed>,
    live: BTreeMap<PathBuf, Parsed>,
    /// Every loaded project's membership: cheap, and what sibling detection
    /// answers from ([`crate::memberships::affected`]).
    projects: Memberships,
    /// The latest loaded project roots, newest first.
    recent: VecDeque<PathBuf>,
    opened: BTreeSet<PathBuf>,
    /// Each Dart project's last batch: its inputs and what they parsed to.
    batches: BTreeMap<PathBuf, Batch>,
    #[cfg(test)]
    pub(crate) parses: usize,
}

/// A project's sources parsed together, as the CLI parses a project with
/// Dart files: each Dart library sees its package siblings (#760).
#[derive(Debug)]
struct Batch {
    config: ProjectConfig,
    texts: Texts,
    results: Vec<Parse>,
}

impl SourceCache {
    pub(crate) fn opened(&mut self, uri: &str, open: bool) {
        if let Some(path) = file_path(uri) {
            if open {
                let _ = self.opened.insert(path);
            } else {
                let _ = self.opened.remove(&path);
                drop(self.live.remove(&path));
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn retained(&self) -> usize {
        self.disk.len() + self.live.len()
    }

    pub(crate) fn documents(&self) -> Vec<DocumentUri> {
        self.opened
            .iter()
            .filter_map(|path| uri_of(path).map(DocumentUri::new))
            .collect()
    }

    pub(crate) fn projects(&self) -> Memberships {
        self.projects.clone()
    }

    /// The nearest project the document belongs to, with the files of every
    /// other project that includes it as neighbours, so a shared source root
    /// sees every program that includes it.
    pub(crate) fn load(
        &mut self,
        uri: &str,
        vfs: Option<&Vfs>,
        text: Option<&str>,
    ) -> Option<Result<Sources, Vec<ProjectError>>> {
        let current = file_path(uri)?;
        let roots = project_roots(&current);
        let (first, rest) = roots.split_first()?;
        let inputs = match osprey_project::discover(first) {
            Ok(inputs) => inputs,
            Err(errors) => return Some(Err(errors)),
        };
        let mut sources = self.project(first, &current, vfs, text, inputs);
        for root in rest {
            self.adopt_project(&mut sources, root, &current, vfs, text);
        }
        Some(Ok(sources))
    }

    /// [`Self::load`] with the files of every project that includes the
    /// document, also when a manifest of its own lists it: a library's uses
    /// stand in the programs built on it. Implements [LSP-WORKSPACE].
    pub(crate) fn load_with_users(
        &mut self,
        uri: &str,
        vfs: &Vfs,
    ) -> Option<Result<Sources, Vec<ProjectError>>> {
        let mut loaded = self.load(uri, Some(vfs), None)?;
        if let Ok(sources) = &mut loaded {
            let current = file_path(uri)?;
            let own = sources.root.clone();
            for root in including_roots(&current)
                .iter()
                .filter(|root| **root != own)
            {
                self.adopt_project(sources, root, &current, Some(vfs), None);
            }
        }
        Some(loaded)
    }

    fn adopt_project(
        &mut self,
        sources: &mut Sources,
        root: &Path,
        current: &Path,
        vfs: Option<&Vfs>,
        text: Option<&str>,
    ) {
        if let Ok(inputs) = osprey_project::discover(root) {
            let more = self.project(root, current, vfs, text, inputs);
            sources.adopt(more);
        }
    }

    fn project(
        &mut self,
        root: &Path,
        current: &Path,
        vfs: Option<&Vfs>,
        text: Option<&str>,
        (config, paths): (ProjectConfig, Vec<PathBuf>),
    ) -> Sources {
        let paths = self.members(root, current, &config, paths);
        let mut sources = Sources::new(root, config);
        self.retain(root, &sources.config, &paths);
        if holds_dart(&paths, &sources.config) {
            self.add_batch(root, &mut sources, paths, |path| {
                live_text(path, current, text, vfs)
            });
            return sources;
        }
        for path in paths {
            let live = live_text(&path, current, text, vfs);
            self.add(&mut sources, path, live);
        }
        sources
    }

    /// Every source of `root`'s project parsed in one batch, reusing the last
    /// batch while no text changed.
    fn add_batch(
        &mut self,
        root: &Path,
        sources: &mut Sources,
        paths: Vec<PathBuf>,
        live: impl Fn(&Path) -> Option<String>,
    ) {
        let mut texts = Vec::new();
        for path in paths {
            match live(&path).map_or_else(|| read(&path), Ok) {
                Ok(text) => texts.push((path, text)),
                Err(errors) => sources.errors.extend(errors),
            }
        }
        for result in self.parsed_batch(root, &sources.config, texts) {
            match result {
                Ok(file) => sources.files.push(file),
                Err(errors) => sources.errors.extend(errors),
            }
        }
    }

    fn parsed_batch(&mut self, root: &Path, config: &ProjectConfig, texts: Texts) -> Vec<Parse> {
        let same = |batch: &&Batch| batch.config == *config && batch.texts == texts;
        if let Some(batch) = self.batches.get(root).filter(same) {
            return batch.results.clone();
        }
        let parsed = osprey_project::parse_texts(texts.clone(), config);
        let results: Vec<Parse> = parsed.into_iter().map(|file| file.map(Arc::new)).collect();
        let batch = Batch {
            config: config.clone(),
            texts,
            results: results.clone(),
        };
        drop(self.batches.insert(root.to_path_buf(), batch));
        results
    }

    fn members(
        &self,
        root: &Path,
        current: &Path,
        config: &ProjectConfig,
        discovered: Vec<PathBuf>,
    ) -> Vec<PathBuf> {
        // The editor's spelling of a file comes first, so it is the one kept.
        let editor = self
            .opened
            .iter()
            .map(PathBuf::as_path)
            .chain(std::iter::once(current))
            .filter(|path| config.contains_source(root, path))
            .map(Path::to_path_buf);
        // `source_roots = ["../model"]` discovers `generate/../model/m.osp`
        // while the editor opened `model/m.osp`, and a symlinked folder
        // (`/var`, `/private/var`) names one file twice: listed once.
        let mut seen = HashSet::new();
        let mut paths: Vec<PathBuf> = editor
            .chain(discovered)
            .map(|path| lexical(&path))
            .filter(|path| seen.insert(canonical_or_given(path)))
            .collect();
        paths.sort();
        paths
    }

    fn add(&mut self, sources: &mut Sources, path: PathBuf, live: Option<String>) {
        let (selected, incomplete) = self.select(path, live, sources.config.flavor);
        sources.incomplete |= incomplete;
        match selected {
            Ok(file) => sources.files.push(file),
            Err(errors) => sources.errors.extend(errors),
        }
    }

    fn select(
        &mut self,
        path: PathBuf,
        live: Option<String>,
        flavor: Option<Flavor>,
    ) -> (Parse, bool) {
        let Some(live) = live else {
            return (self.disk_file(path, flavor), false);
        };
        match self.parse(path.clone(), live, flavor, true) {
            Ok(file) => (Ok(file), false),
            Err(errors) => (self.disk_file(path, flavor).or(Err(errors)), true),
        }
    }

    fn disk_file(&mut self, path: PathBuf, flavor: Option<Flavor>) -> Parse {
        read(&path).and_then(|text| self.parse(path, text, flavor, false))
    }

    fn parse(
        &mut self,
        path: PathBuf,
        text: String,
        configured: Option<Flavor>,
        live: bool,
    ) -> Parse {
        let caches = [&self.live, &self.disk];
        let mut known = caches.iter().filter_map(|cache| cache.get(&path));
        if let Some(parsed) = known.find(|p| p.matches(&text, configured)) {
            return parsed.result.clone();
        }
        let parsed = Parsed::new(path.clone(), text, configured);
        #[cfg(test)]
        {
            self.parses += 1;
        }
        let result = parsed.result.clone();
        let cache = if live { &mut self.live } else { &mut self.disk };
        drop(cache.insert(path, parsed));
        result
    }

    fn retain(&mut self, root: &Path, config: &ProjectConfig, paths: &[PathBuf]) {
        let members = Arc::new(Membership {
            config: config.clone(),
            paths: paths.iter().cloned().collect(),
        });
        drop(self.projects.insert(root.to_path_buf(), members));
        self.recent.retain(|recent| recent != root);
        self.recent.push_front(root.to_path_buf());
        self.recent.truncate(RECENT_PROJECTS);
        let kept = self.kept(RECENT_PROJECTS);
        self.trim_to(&kept);
    }

    /// Release closed projects' syntax once nothing is left to check [LSP-MEMORY-RETENTION].
    pub(crate) fn rest(&mut self) -> BTreeSet<PathBuf> {
        self.recent.clear();
        let kept = self.kept(0);
        self.trim_to(&kept);
        kept
    }

    fn trim_to(&mut self, kept: &BTreeSet<PathBuf>) {
        let keep = |path: &PathBuf, _: &mut Parsed| {
            kept.iter()
                .filter_map(|root| self.projects.get(root))
                .any(|members| members.paths.contains(path))
        };
        self.disk.retain(keep);
        self.live.retain(keep);
        self.batches.retain(|root, _| kept.contains(root));
    }

    /// The project roots whose memory stays: each open document's own
    /// project, and the `recent` most recently loaded ones. A shared file many
    /// projects list pins only its own, never every dependent.
    pub(crate) fn kept(&self, recent: usize) -> BTreeSet<PathBuf> {
        self.opened
            .iter()
            .filter_map(|path| self.owner(path))
            .chain(self.recent.iter().take(recent).cloned())
            .collect()
    }

    /// The enclosing manifest's project when it lists `path`, else the first
    /// loaded project that does.
    fn owner(&self, path: &Path) -> Option<PathBuf> {
        let lists = |root: &PathBuf| {
            self.projects
                .get(root)
                .is_some_and(|members| members.paths.contains(path))
        };
        project_root(path).filter(lists).or_else(|| {
            self.projects
                .iter()
                .find(|(_, members)| members.paths.contains(path))
                .map(|(root, _)| root.clone())
        })
    }
}

/// Whether a project parses its sources as one batch: it holds Dart files.
fn holds_dart(paths: &[PathBuf], config: &ProjectConfig) -> bool {
    config.flavor == Some(Flavor::Dart)
        || paths
            .iter()
            .any(|path| path.extension().is_some_and(|ext| ext == "dart"))
}

fn read(path: &Path) -> Result<String, Vec<ProjectError>> {
    std::fs::read_to_string(path).map_err(|error| {
        vec![ProjectError {
            message: error.to_string(),
            path: Some(path.to_path_buf()),
            line: None,
            column: None,
        }]
    })
}

impl Parsed {
    fn new(path: PathBuf, text: String, configured: Option<Flavor>) -> Self {
        let result = osprey_project::parse_text(path, text.clone(), configured).map(Arc::new);
        Self {
            failed_text: result.is_err().then_some(text),
            configured,
            result,
        }
    }

    fn matches(&self, text: &str, configured: Option<Flavor>) -> bool {
        let stored = self
            .result
            .as_ref()
            .map_or(self.failed_text.as_deref(), |file| {
                Some(file.source.as_str())
            });
        self.configured == configured && stored == Some(text)
    }
}

fn live_text(path: &Path, current: &Path, text: Option<&str>, vfs: Option<&Vfs>) -> Option<String> {
    if text.is_some() && same_path(path, current) {
        return text.map(str::to_owned);
    }
    vfs?.text(&DocumentUri::new(uri_of(path)?))
}

fn sibling(file: &Arc<SourceFile>) -> Option<Sibling> {
    Some(Sibling {
        uri: uri_of(&lexical(&file.path))?,
        file: Arc::clone(file),
    })
}
