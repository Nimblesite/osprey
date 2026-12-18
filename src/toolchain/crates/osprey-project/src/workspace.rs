//! Dependency source the package client would build with: an installed release
//! under `.osprey/packages`, else a workspace package beside the one naming it.
//! Implements [PACKAGE-WORKSPACE].

use crate::discipline::{locate, INSTALL_ROOT};
use crate::manifest_codec as codec;
use crate::ProjectConfig;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Adds the source of every dependency, transitively: the release the package
/// client installed for it (#441), else the package beside `root` under the key
/// its own manifest declares. A declared `path` is a discipline's, so it is not
/// touched, and neither is a package whose manifest declares `[discipline]`: a
/// checker is a program the compiler builds and runs, never source it compiles
/// into the project, however the package client installed it.
pub(crate) fn adopt(root: &Path, config: &mut ProjectConfig) {
    let mut pending = config.dependencies.clone();
    let mut seen = BTreeSet::new();
    while let Some(dependency) = pending.pop() {
        if !seen.insert(dependency.name.clone()) || dependency.path.is_some() {
            continue;
        }
        let Some((prefix, sibling)) =
            release(root, &dependency.name).or_else(|| sibling(root, &dependency.name))
        else {
            continue;
        };
        if sibling.discipline.is_some() {
            continue;
        }
        extend(&mut config.source_roots, &prefix, &sibling.source_roots);
        extend(&mut config.python_sources, &prefix, &sibling.python_sources);
        extend(
            &mut config.typescript_sources,
            &prefix,
            &sibling.typescript_sources,
        );
        extend(&mut config.dart_sources, &prefix, &sibling.dart_sources);
        pending.extend(sibling.dependencies);
    }
}

/// The installed release of `key` and its manifest, as a path relative to `root`.
fn release(root: &Path, key: &str) -> Option<(PathBuf, ProjectConfig)> {
    let directory = locate(root, key)?;
    let manifest = directory.join("osprey.toml");
    let config = ProjectConfig::parse(&std::fs::read_to_string(&manifest).ok()?, &manifest).ok()?;
    Some((directory.strip_prefix(root).ok()?.to_path_buf(), config))
}

/// The directory named by the key's last segment beside `root`, when its
/// manifest declares exactly that key: a directory name alone proves nothing.
/// A key the package client installed is never a sibling, even with no release yet.
fn sibling(root: &Path, key: &str) -> Option<(PathBuf, ProjectConfig)> {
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
