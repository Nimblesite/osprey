//! The project a file sits in, for refusing to run any file of a project that has an error.
//! Implements [COMPILER-RED-FILE] (docs/specs/tooling/ErrorMessages.md).

use super::CompilationInput;
use crate::test_discovery::is_test_file;
use osprey_project::ProjectError;
use std::path::Path;

impl CompilationInput {
    /// The project of the nearest `osprey.toml` above `path`, assembled without its test files:
    /// each of those is a suite of its own ([TESTING-FILE-PROJECT]). `None` when no project
    /// holds the file, or when the project has nothing but suites. A copy that a type discipline's
    /// checker compiles lies in the project's cache and is none of its files: checking the project
    /// for it would start that checker again, without end.
    pub(crate) fn enclosing_project(path: &str) -> Option<Result<Self, Vec<ProjectError>>> {
        // A bare file name has no parent to search; its working directory does.
        let placed = std::path::absolute(path).unwrap_or_else(|_| path.into());
        let root = osprey_project::project_root(&placed)?;
        if osprey_project::paths::is_generated(&root, &placed) {
            return None;
        }
        // A manifest may name a test file as its entry, and then the project cannot do without it.
        let entry = osprey_project::manifest_config(&root).and_then(|config| config.entry);
        let loaded = osprey_project::load_selected(&root, |source| {
            !is_test_file(source)
                || entry
                    .as_deref()
                    .is_some_and(|entry| source.ends_with(entry))
        });
        match loaded {
            Ok((_, sources)) if sources.is_empty() => None,
            Ok((config, sources)) => Some(Self::assembled_source(&shown(&root), &config, &sources)),
            Err(errors) => Some(Err(errors)),
        }
    }
}

fn shown(root: &Path) -> String {
    root.display().to_string()
}
