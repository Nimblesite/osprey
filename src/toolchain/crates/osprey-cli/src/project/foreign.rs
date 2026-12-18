//! Which assembled sources another project owns ([ANALYZER-PERF-ROOTS]).
use osprey_project::ProjectConfig;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Each owning root's manifest, read once.
pub(super) type Manifests = HashMap<PathBuf, Option<ProjectConfig>>;

/// Whether the project at `owner` lists `file` among its sources, reading each
/// manifest once. An unreadable manifest lists nothing.
pub(super) fn lists_source(manifests: &mut Manifests, owner: &Path, file: &Path) -> bool {
    let config = manifests.entry(owner.to_path_buf()).or_insert_with(|| {
        osprey_project::discover(owner)
            .ok()
            .map(|(config, _)| config)
    });
    config
        .as_ref()
        .is_some_and(|config| config.contains_source(owner, file))
}
