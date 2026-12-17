//! Which documents a batch of changed files affects [LSP-DIAGNOSTICS-SCOPE].

use crate::workspace::file_path;
use lspkit::vfs::DocumentUri;
use osprey_project::ProjectConfig;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One loaded project's settings and the files it lists.
#[derive(Debug)]
pub(crate) struct Membership {
    pub(crate) config: ProjectConfig,
    pub(crate) paths: BTreeSet<PathBuf>,
}

/// Every loaded project by root. Shared, so a batch is placed without holding
/// the lock the next project load needs.
pub(crate) type Memberships = BTreeMap<PathBuf, Arc<Membership>>;

/// The nearest manifest's folder for each folder one batch asks about, so the
/// files of a folder share a single search of the disk (#384).
#[derive(Debug, Default)]
pub(crate) struct Manifests(HashMap<PathBuf, Option<PathBuf>>);

impl Manifests {
    fn enclosing(&mut self, file: &Path) -> Option<PathBuf> {
        file.parent().and_then(|folder| self.nearest(folder))
    }

    fn nearest(&mut self, folder: &Path) -> Option<PathBuf> {
        if let Some(known) = self.0.get(folder) {
            return known.clone();
        }
        let found = if folder.join("osprey.toml").is_file() {
            Some(folder.to_path_buf())
        } else {
            folder.parent().and_then(|parent| self.nearest(parent))
        };
        drop(self.0.insert(folder.to_path_buf(), found.clone()));
        found
    }

    /// How many folders were searched.
    #[cfg(test)]
    pub(crate) fn searched(&self) -> usize {
        self.0.len()
    }
}

/// The `documents` a change to any of `changed` can alter: the two share an
/// enclosing manifest, or a loaded project that lists the document is the
/// changed file's own or lists that file too.
pub(crate) fn affected(
    projects: &Memberships,
    manifests: &mut Manifests,
    documents: Vec<DocumentUri>,
    changed: &[DocumentUri],
) -> Vec<DocumentUri> {
    let changed = paths(changed);
    let roots: BTreeSet<PathBuf> = changed
        .iter()
        .filter_map(|path| manifests.enclosing(path))
        .collect();
    // A project's own manifest counts: a root it lists may live elsewhere.
    let lists = |root: &Path, members: &Membership, path: &Path| {
        path == root.join("osprey.toml") || members.config.contains_source(root, path)
    };
    let touched = projects
        .iter()
        .filter(|(root, members)| {
            roots.contains(*root) || changed.iter().any(|path| lists(root, members, path))
        })
        .collect::<Vec<_>>();
    let mut alters = |path: PathBuf| {
        manifests
            .enclosing(&path)
            .is_some_and(|root| roots.contains(&root))
            || touched
                .iter()
                .any(|(root, members)| lists(root, members, &path))
    };
    let mut documents = documents;
    documents.retain(|document| file_path(document.as_str()).is_some_and(&mut alters));
    documents
}

fn paths(documents: &[DocumentUri]) -> Vec<PathBuf> {
    documents
        .iter()
        .filter_map(|document| file_path(document.as_str()))
        .collect()
}
