//! Dependency source the package client would build with: an installed release
//! under `.osprey/packages`, else a workspace package beside the one naming it.
//! Implements [PACKAGE-WORKSPACE].

use crate::discipline::{locate, LockDigests, INSTALL_ROOT};
use crate::manifest::Dependency;
use crate::manifest_codec as codec;
use crate::{ProjectConfig, ProjectError};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Adds the source of every dependency, transitively: the release the package
/// client installed for it (#441), else the package beside `root` under the key
/// its own manifest declares. A root `path` dependency is a discipline's, so
/// its sources are not adopted; a transitive `[discipline]` dependency from an
/// adopted library package IS forwarded into `config.dependencies` so callers
/// across package boundaries are still checked ([TYPES-DISCIPLINE-FACTS]).
pub(crate) fn adopt(root: &Path, config: &mut ProjectConfig) -> Result<(), Vec<ProjectError>> {
    let locked = LockDigests::load(root).map_err(|error| vec![error])?;
    let mut pending: Vec<(PathBuf, Dependency)> = config
        .dependencies
        .iter()
        .cloned()
        .map(|dep| (PathBuf::new(), dep))
        .collect();
    let mut seen = BTreeSet::new();
    let mut listed: BTreeSet<String> = config
        .dependencies
        .iter()
        .map(|dep| dep.name.clone())
        .collect();
    let mut errors = Vec::new();
    while let Some((owner_prefix, dependency)) = pending.pop() {
        if !seen.insert(dependency.name.clone()) {
            continue;
        }
        if let Some(rel_path) = &dependency.path {
            adopt_transitive_path_discipline(
                root,
                &owner_prefix,
                &dependency.name,
                rel_path,
                &mut listed,
                config,
            );
            continue;
        }
        let found = match resolve_package(root, &owner_prefix, &dependency.name, locked.as_ref()) {
            Ok(found) => found,
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        let Some((prefix, package_config)) = found else {
            continue;
        };
        if package_config.discipline.is_some() {
            if !owner_prefix.as_os_str().is_empty() && listed.insert(dependency.name.clone()) {
                let path = (!prefix.starts_with(INSTALL_ROOT)).then_some(prefix);
                config.dependencies.push(Dependency {
                    name: dependency.name,
                    path,
                });
            }
            continue;
        }
        adopt_sources(config, &prefix, &package_config);
        for nested in package_config.dependencies {
            pending.push((prefix.clone(), nested));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn adopt_sources(config: &mut ProjectConfig, prefix: &Path, package_config: &ProjectConfig) {
    extend(
        &mut config.source_roots,
        prefix,
        &package_config.source_roots,
    );
    extend(
        &mut config.python_sources,
        prefix,
        &package_config.python_sources,
    );
    extend(
        &mut config.typescript_sources,
        prefix,
        &package_config.typescript_sources,
    );
    extend(
        &mut config.dart_sources,
        prefix,
        &package_config.dart_sources,
    );
}

fn adopt_transitive_path_discipline(
    root: &Path,
    owner_prefix: &Path,
    name: &str,
    rel_path: &Path,
    listed: &mut BTreeSet<String>,
    config: &mut ProjectConfig,
) {
    if owner_prefix.as_os_str().is_empty() {
        return;
    }
    let resolved = owner_prefix.join(rel_path);
    let manifest = root.join(&resolved).join("osprey.toml");
    let Some(text) = std::fs::read_to_string(&manifest).ok() else {
        return;
    };
    let Some(pkg) = ProjectConfig::parse(&text, &manifest).ok() else {
        return;
    };
    if pkg.discipline.is_some() && listed.insert(name.to_owned()) {
        config.dependencies.push(Dependency {
            name: name.to_owned(),
            path: Some(resolved),
        });
    }
}

fn resolve_package(
    root: &Path,
    owner_prefix: &Path,
    key: &str,
    locked: Option<&LockDigests>,
) -> Result<Option<(PathBuf, ProjectConfig)>, ProjectError> {
    if let Some(found) = release(root, key, locked)? {
        return Ok(Some(found));
    }
    if let Some(found) = sibling(root, key) {
        return Ok(Some(found));
    }
    if !owner_prefix.as_os_str().is_empty()
        && let Some((rel, cfg)) = sibling(&root.join(owner_prefix), key)
    {
        return Ok(Some((owner_prefix.join(rel), cfg)));
    }
    Ok(None)
}

/// The installed release of `key` and its manifest, as a path relative to `root`.
fn release(
    root: &Path,
    key: &str,
    locked: Option<&LockDigests>,
) -> Result<Option<(PathBuf, ProjectConfig)>, ProjectError> {
    let Some(directory) = locate(root, key, locked)? else {
        return Ok(None);
    };
    let manifest = directory.join("osprey.toml");
    let Some(text) = std::fs::read_to_string(&manifest).ok() else {
        return Ok(None);
    };
    let Some(config) = ProjectConfig::parse(&text, &manifest).ok() else {
        return Ok(None);
    };
    let Some(prefix) = directory.strip_prefix(root).ok() else {
        return Ok(None);
    };
    Ok(Some((prefix.to_path_buf(), config)))
}

/// The directory named by the key's last segment beside `root`, when its
/// manifest declares exactly that key: a directory name alone proves nothing.
/// A key the package client installed is never a sibling, even with no release yet.
pub(crate) fn sibling(root: &Path, key: &str) -> Option<(PathBuf, ProjectConfig)> {
    if root.join(INSTALL_ROOT).join(key).exists() {
        return None;
    }
    let directory = key.rsplit('/').next()?;
    let package = root.join("..").join(directory);
    if crate::paths::canonical(&package).ok()? == crate::paths::canonical(root).ok()? {
        return None;
    }
    let manifest = package.join("osprey.toml");
    let text = std::fs::read_to_string(&manifest).ok()?;
    (package_key(&text).as_deref() == Some(key))
        .then(|| ProjectConfig::parse(&text, &manifest).ok())
        .flatten()
        .map(|config| (Path::new("..").join(directory), config))
}

/// `[package].name`, which the compiler otherwise leaves to the package client.
fn package_key(manifest: &str) -> Option<String> {
    let mut section = String::new();
    for (_, line) in codec::logical_lines(manifest) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_string();
        } else if section == "package"
            && let Some(("name", value)) =
                codec::split_assignment(&line).map(|(key, value)| (key.trim(), value.trim()))
        {
            return codec::parse_string(value).ok();
        }
    }
    None
}

fn extend(listed: &mut Vec<PathBuf>, prefix: &Path, adopted: &[PathBuf]) {
    for path in adopted.iter().map(|path| prefix.join(path)) {
        if !listed.contains(&path) {
            listed.push(path);
        }
    }
}
