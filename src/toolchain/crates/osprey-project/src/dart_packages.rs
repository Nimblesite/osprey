//! Library identities for selected local Dart sources ([FLAVOR-DART-SELECT]).
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;
use url::Url;

use crate::{discipline, paths, ProjectConfig, ProjectError, SourceFile};
use osprey_syntax::Flavor;

type Roots = Vec<(PathBuf, String)>;

pub(crate) fn package_roots(config: &ProjectConfig) -> Result<Roots, ProjectError> {
    let root = paths::canonical_or_given(&config.directory);
    let manifest = root.join(".dart_tool/package_config.json");
    let result = match std::fs::read_to_string(&manifest) {
        Ok(text) => read_roots(&manifest, &text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(vec![(root.join("lib"), config.name.clone())])
        }
        Err(error) => Err(error.to_string()),
    };
    result.map_err(|message| ProjectError {
        message: format!("Dart package configuration: {message}"),
        path: Some(manifest),
        line: None,
        column: None,
    })
}

fn read_roots(manifest: &Path, text: &str) -> Result<Roots, String> {
    let config: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if config.get("configVersion").and_then(Value::as_u64) != Some(2) {
        return Err("expected configVersion 2".into());
    }
    let base = Url::from_file_path(manifest).map_err(|()| "invalid manifest path")?;
    let mut names = BTreeSet::new();
    let mut directories = BTreeSet::new();
    config
        .get("packages")
        .and_then(Value::as_array)
        .ok_or("expected a packages array")?
        .iter()
        .map(|package| {
            let (directory, name) = resolve_root(&base, package)?;
            if !names.insert(name.clone()) || !directories.insert(directory.clone()) {
                return Err(format!(
                    "duplicate package name or library directory for {name}"
                ));
            }
            Ok((directory, name))
        })
        .collect()
}

fn resolve_root(base: &Url, package: &Value) -> Result<(PathBuf, String), String> {
    let name = string_property(package, "name").ok_or("expected a package name")?;
    let uri = string_property(package, "rootUri").ok_or("expected a rootUri")?;
    let (directory, root) = directory_at(base, uri)?;
    let package_uri = package
        .get("packageUri")
        .map(|value| value.as_str().ok_or("expected a string packageUri"))
        .transpose()?
        .unwrap_or_default();
    if package_uri.starts_with(['/', '\\']) || Url::parse(package_uri).is_ok() {
        return Err(format!("packageUri for {name} must be relative"));
    }
    let (_, library) = directory_at(&directory, package_uri)?;
    if !library.starts_with(&root) {
        return Err(format!("packageUri for {name} escapes its rootUri"));
    }
    Ok((library, name.to_owned()))
}

fn directory_at(base: &Url, relative: &str) -> Result<(Url, PathBuf), String> {
    let url = base.join(relative).map_err(|error| error.to_string())?;
    if url.query().is_some() || url.fragment().is_some() {
        return Err("package URI contains a query or fragment".into());
    }
    let path = url
        .to_file_path()
        .map_err(|()| "expected a local file URI")?;
    let path = paths::canonical_or_given(&path);
    let directory = Url::from_directory_path(&path).map_err(|()| "invalid directory URI")?;
    Ok((directory, path))
}

fn string_property<'a>(package: &'a Value, name: &str) -> Option<&'a str> {
    package.get(name).and_then(Value::as_str)
}

pub(crate) fn identity<'a>(roots: &'a Roots, path: &Path) -> Option<(&'a str, String)> {
    roots
        .iter()
        .filter_map(|(root, package)| {
            let relative = path.strip_prefix(root).ok()?.to_str()?;
            Some((root, package, relative))
        })
        .max_by_key(|(root, _, _)| root.as_os_str().len())
        .map(|(_, package, relative)| {
            (
                package.as_str(),
                relative.replace(std::path::MAIN_SEPARATOR, "/"),
            )
        })
}

/// Parse every Dart source of a load together, so each library sees its
/// package siblings; a file whose checker discipline is not `hm` keeps only
/// its outline and never reports a parse error.
pub(crate) fn parse_batch(
    entries: Vec<(usize, PathBuf, String)>,
    config: &ProjectConfig,
    results: &mut [Option<SourceFile>],
    errors: &mut Vec<ProjectError>,
) {
    if entries.is_empty() {
        return;
    }
    let types = config.types.as_deref();
    let roots = match package_roots(config) {
        Ok(roots) => roots,
        Err(error) => {
            errors.push(error);
            return;
        }
    };
    let entry = config
        .entry
        .as_ref()
        .map(|p| paths::canonical_or_given(&config.directory.join(p)));
    let identities: Vec<_> = entries
        .iter()
        .map(|(_, path, _)| identity(&roots, path))
        .collect();
    let inputs: Vec<_> = entries
        .iter()
        .zip(&identities)
        .map(|((_, path, source), identity)| {
            let library = identity
                .as_ref()
                .map(|(package, name)| osprey_syntax::DartLibrary {
                    package,
                    path: name,
                    entry: entry.as_ref().map(|configured| path == configured),
                });
            (source.as_str(), library)
        })
        .collect();
    let entry_namespace = config.default_namespace.as_deref().unwrap_or(&config.name);
    let mut batch = osprey_syntax::parse_dart_library_batch(&inputs, Some(entry_namespace));
    let dart_has_main = batch
        .files
        .iter()
        .any(|file| crate::assemble::has_namespace_main(&file.program.statements));
    let foreign_entry = foreign_entry_index(results, dart_has_main, entry.as_deref());
    let foreign = results
        .iter_mut()
        .enumerate()
        .filter_map(|(idx, slot)| Some((&mut slot.as_mut()?.program, foreign_entry == Some(idx))));
    batch.entry_handlers.install(foreign, entry_namespace);
    for (input, ((idx, path, source), file)) in entries.into_iter().zip(batch.files).enumerate() {
        let outline_only = discipline::marker(&source)
            .or(types)
            .unwrap_or(discipline::HM)
            != discipline::HM;
        if !file.errors.is_empty() && !outline_only {
            errors.extend(file.errors.into_iter().map(|error| ProjectError {
                message: error.message,
                path: Some(path.clone()),
                line: usize::try_from(error.position.line).ok(),
                column: usize::try_from(error.position.column).ok(),
            }));
            continue;
        }
        if let Some(slot) = results.get_mut(idx) {
            *slot = Some(SourceFile {
                path,
                flavor: Flavor::Dart,
                source: batch.joined.remove(&input).unwrap_or(source),
                program: file.program,
                discipline: None,
            });
        }
    }
}

/// The index in `results` of the non-Dart entry source, matching `assemble::choose_entry`.
/// Only the entry source may declare file-scope `mut` cells ([MODULES-FILE-SCOPE-BINDING]).
fn foreign_entry_index(
    results: &[Option<SourceFile>],
    dart_has_main: bool,
    entry: Option<&Path>,
) -> Option<usize> {
    if let Some(configured) = entry {
        return results.iter().position(|slot| {
            slot.as_ref()
                .is_some_and(|file| paths::canonical_or_given(&file.path) == configured)
        });
    }
    if dart_has_main {
        return None;
    }
    let find = |pred: fn(&[osprey_ast::Stmt]) -> bool| {
        results
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|f| pred(&f.program.statements)))
    };
    find(crate::assemble::has_namespace_main)
        .or_else(|| find(crate::assemble::has_executable))
        .or_else(|| results.first().and_then(Option::as_ref).map(|_| 0))
}
