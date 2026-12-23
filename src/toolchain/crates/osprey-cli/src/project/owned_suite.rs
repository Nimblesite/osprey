//! A test file that belongs to a project runs against that project's code.
//! Implements [TESTING-FILE-PROJECT] (docs/specs/tooling/TestRunner.md).

use super::CompilationInput;
use crate::test_discovery::is_test_file;
use osprey_project::{discipline, ProjectError};
use std::path::{Path, PathBuf};

impl CompilationInput {
    /// The suite for `path` when it is a `*.test.*` file its nearest
    /// `osprey.toml` lists as a source: every non-test source of that project
    /// plus this file as the entry, so its imports resolve while sibling
    /// suites stay out of the run. `None` leaves the file standalone.
    pub(crate) fn owned_test_suite(path: &str) -> Option<Result<Self, Vec<ProjectError>>> {
        let file = Path::new(path);
        if !is_test_file(file) {
            return None;
        }
        let root = osprey_project::project_root(file)?;
        if osprey_project::lists_source(&root, file) != Some(true) {
            return None;
        }
        let suite = canonical(file);
        Some(Self::load_suite(path, &root, &suite))
    }

    /// The project that lists `path`, when a type discipline checks that file, by
    /// its header or the project's `types`: its checker runs and says what the
    /// project check says. A file no project lists is refused. `None` when plain
    /// type checking is all it asks for. Implements [TYPES-DISCIPLINE-SELECT-LONE].
    pub(crate) fn disciplined(path: &str, source: &str) -> Option<Result<Self, Vec<ProjectError>>> {
        let file = Path::new(path);
        // A bare file name has no parent to search; its working directory does.
        let placed = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
        let owner = osprey_project::project_root(&placed)
            .filter(|root| osprey_project::lists_source(root, &placed) != Some(false));
        let Some(root) = owner else {
            return refused(discipline::unchecked(file, source));
        };
        let config = osprey_project::manifest_config(&root)
            .unwrap_or_else(|| osprey_project::ProjectConfig::for_root(&root));
        if discipline::select(&config, source) == discipline::HM {
            return refused(discipline::unread_contracts(file, source));
        }
        Some(Self::load_project(&root.display().to_string()))
    }

    fn load_suite(path: &str, root: &Path, suite: &Path) -> Result<Self, Vec<ProjectError>> {
        let (mut config, sources) = osprey_project::load_selected(root, |source| {
            !is_test_file(source) || canonical(source) == suite
        })?;
        config.entry = sources
            .iter()
            .find(|source| canonical(&source.path) == suite)
            .map(|source| source.path.clone());
        Self::assembled_source(path, &config, &sources)
    }
}

/// The file refused for `errors`, or `None` when there are none.
fn refused(errors: Vec<ProjectError>) -> Option<Result<CompilationInput, Vec<ProjectError>>> {
    (!errors.is_empty()).then_some(Err(errors))
}

/// One spelling per file, so `tests/./a.test.osp` and `tests/a.test.osp` match.
fn canonical(path: &Path) -> PathBuf {
    osprey_project::paths::canonical_or_given(path)
}
