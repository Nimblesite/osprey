//! The discipline registry of [TYPES-DISCIPLINE-REGISTRY] (spec 0050): the
//! `[discipline]` tables found among a project's dependencies. The compiler
//! holds no list of names; everything here is read from manifests on disk.

use super::ERROR_PREFIX;
use crate::manifest::Dependency;
use crate::{ProjectConfig, ProjectError};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// Where the package client installs a dependency: `.osprey/packages/@org/name/<digest>/`.
pub(crate) const INSTALL_ROOT: &str = ".osprey/packages";

const LOCK_FILE: &str = "osprey.lock";

#[derive(Deserialize)]
struct LockfileDoc {
    #[serde(default)]
    packages: Vec<LockedEntry>,
}

#[derive(Deserialize)]
struct LockedEntry {
    release: LockedRelease,
}

#[derive(Deserialize)]
struct LockedRelease {
    digest: String,
    package: LockedPackage,
}

#[derive(Deserialize)]
struct LockedPackage {
    scope: String,
    name: String,
}

/// Pinned package release digests read from a project's `osprey.lock` (#635).
#[derive(Debug, Default)]
pub(crate) struct LockDigests {
    path: PathBuf,
    entries: BTreeMap<String, String>,
}

impl LockDigests {
    /// Load `osprey.lock` if present under `project`.
    pub(crate) fn load(project: &Path) -> Result<Option<Self>, ProjectError> {
        let path = project.join(LOCK_FILE);
        if !path.is_file() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&path).map_err(|err| ProjectError::io(&path, &err))?;
        let doc: LockfileDoc = serde_json::from_str(&text)
            .map_err(|err| lock_error(&path, format!("`{LOCK_FILE}` is malformed: {err}")))?;
        let mut entries = BTreeMap::new();
        for entry in doc.packages {
            let key = package_key(&entry.release.package);
            let digest = clean_digest(&path, &key, &entry.release.digest)?;
            drop(entries.insert(key, digest));
        }
        Ok(Some(Self { path, entries }))
    }
}

fn package_key(pkg: &LockedPackage) -> String {
    if pkg.scope.starts_with('@') {
        format!("{}/{}", pkg.scope, pkg.name)
    } else {
        format!("@{}/{}", pkg.scope, pkg.name)
    }
}

fn clean_digest(lock_path: &Path, key: &str, raw: &str) -> Result<String, ProjectError> {
    let hex = raw.strip_prefix("sha256:").unwrap_or(raw);
    let mut parts = Path::new(hex).components();
    let safe = matches!(parts.next(), Some(Component::Normal(_)))
        && parts.next().is_none()
        && !hex.is_empty()
        && !hex.contains(['/', '\\']);
    if !safe {
        return Err(lock_error(
            lock_path,
            format!("`{LOCK_FILE}` has an invalid digest `{raw}` for `{key}`"),
        ));
    }
    Ok(hex.to_owned())
}

fn lock_error(path: &Path, message: String) -> ProjectError {
    ProjectError {
        message,
        path: Some(path.to_path_buf()),
        line: None,
        column: None,
    }
}

/// One registered discipline: a dependency whose manifest declares `[discipline]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discipline {
    /// The word after `types=`.
    pub name: String,
    /// The `@org/name` of the package that registers it.
    pub package: String,
    /// The package directory holding its manifest.
    pub root: PathBuf,
    /// Absolute path of the checker program: one source file, or a project
    /// directory with its own `osprey.toml` whose entry is the checker.
    pub checker: PathBuf,
    /// Per-module time limit for the checker process.
    pub timeout: Duration,
}

/// Every discipline the project's dependencies register, by name.
#[derive(Debug, Default, Clone)]
pub struct Registry {
    by_name: BTreeMap<String, Discipline>,
}

impl Registry {
    /// Read the `[discipline]` table of every `[dependencies]` entry.
    ///
    /// # Errors
    /// Two dependencies registering one name is a `discipline-error` naming
    /// both packages; an unreadable dependency manifest is reported once.
    pub fn discover(config: &ProjectConfig) -> Result<Self, ProjectError> {
        let mut registry = Self::default();
        let locked = LockDigests::load(&config.directory)?;
        for dependency in &config.dependencies {
            let Some(root) = dependency_root(&config.directory, dependency, locked.as_ref())?
            else {
                continue;
            };
            if let Some(discipline) = read(&root, dependency)? {
                registry.insert(discipline)?;
            }
        }
        Ok(registry)
    }

    /// Build a registry from test fixtures.
    ///
    /// # Errors
    /// Duplicate names are rejected exactly as from disk.
    #[cfg(test)]
    pub(super) fn from_disciplines(disciplines: Vec<Discipline>) -> Result<Self, ProjectError> {
        let mut registry = Self::default();
        for discipline in disciplines {
            registry.insert(discipline)?;
        }
        Ok(registry)
    }

    /// The discipline registered under `name`, if any.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Discipline> {
        self.by_name.get(name)
    }

    fn insert(&mut self, discipline: Discipline) -> Result<(), ProjectError> {
        if let Some(existing) = self.by_name.get(&discipline.name) {
            return Err(duplicate(existing, &discipline));
        }
        let _previous = self.by_name.insert(discipline.name.clone(), discipline);
        Ok(())
    }
}

/// A dependency's directory: its `path` when given, else the single installed
/// release under `.osprey/packages/<name>/`, else a workspace sibling package
/// declaring that key ([PACKAGE-WORKSPACE]). A dependency with none is not a
/// discipline and is skipped; the solver reports missing packages.
fn dependency_root(
    project: &Path,
    dependency: &Dependency,
    locked: Option<&LockDigests>,
) -> Result<Option<PathBuf>, ProjectError> {
    match &dependency.path {
        Some(path) => Ok(Some(project.join(path))),
        None => match locate(project, &dependency.name, locked)? {
            Some(installed) => Ok(Some(installed)),
            None => Ok(crate::workspace::sibling(project, &dependency.name)
                .map(|(prefix, _)| project.join(prefix))),
        },
    }
}

/// The installed release of `key` under `.osprey/packages/<key>/`: pinned by
/// `osprey.lock` when listed there, else the unique installed release (#635).
pub(crate) fn locate(
    project: &Path,
    key: &str,
    locked: Option<&LockDigests>,
) -> Result<Option<PathBuf>, ProjectError> {
    let installed = project.join(INSTALL_ROOT).join(key);
    if let Some(lock) = locked
        && let Some(digest) = lock.entries.get(key)
    {
        return locate_locked(&installed, &lock.path, key, digest);
    }
    locate_unique(&installed, key)
}

fn locate_locked(
    installed: &Path,
    lock_path: &Path,
    key: &str,
    digest: &str,
) -> Result<Option<PathBuf>, ProjectError> {
    let pinned = installed.join(digest);
    if pinned.join("osprey.toml").is_file() {
        return Ok(Some(pinned));
    }
    if installed.exists() {
        return Err(lock_error(
            lock_path,
            format!(
                "The installed directory for `{key}` does not contain digest `{digest}` pinned in `{LOCK_FILE}`. Run `osprey-pkg fetch` to install the locked release."
            ),
        ));
    }
    Ok(None)
}

fn locate_unique(installed: &Path, key: &str) -> Result<Option<PathBuf>, ProjectError> {
    let Ok(entries) = std::fs::read_dir(installed) else {
        return Ok(None);
    };
    let mut releases: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.join("osprey.toml").is_file())
        .collect();
    match releases.len() {
        0 => Ok(None),
        1 => Ok(releases.pop()),
        count => Err(lock_error(
            installed,
            format!(
                "Found {count} installed releases of `{key}` under `{INSTALL_ROOT}/{key}` with no `{LOCK_FILE}` entry pinning one. Run `osprey-pkg fetch` or pin `{key}` in `{LOCK_FILE}`."
            ),
        )),
    }
}

fn read(root: &Path, dependency: &Dependency) -> Result<Option<Discipline>, ProjectError> {
    let manifest = root.join("osprey.toml");
    let text = match std::fs::read_to_string(&manifest) {
        Ok(text) => text,
        Err(error) => return Err(ProjectError::io(&manifest, &error)),
    };
    let config = ProjectConfig::parse(&text, &manifest).map_err(|errors| ProjectError {
        message: format!(
            "{ERROR_PREFIX}: manifest of `{}` is malformed: {}",
            dependency.name,
            errors.first().map_or("", |error| error.message.as_str())
        ),
        path: Some(manifest.clone()),
        line: None,
        column: None,
    })?;
    Ok(config.discipline.map(|decl| Discipline {
        name: decl.name,
        package: dependency.name.clone(),
        root: root.to_path_buf(),
        checker: root.join(decl.checker),
        timeout: Duration::from_secs(decl.timeout_seconds),
    }))
}

fn duplicate(first: &Discipline, second: &Discipline) -> ProjectError {
    ProjectError {
        message: format!(
            "{ERROR_PREFIX}: type discipline `{}` is registered by both `{}` and `{}`; \
             depend on one of them",
            first.name, first.package, second.package
        ),
        path: Some(second.root.join("osprey.toml")),
        line: None,
        column: None,
    }
}
