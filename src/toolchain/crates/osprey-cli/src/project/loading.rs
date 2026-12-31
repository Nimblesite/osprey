//! A project read from its directory or its manifest.

use super::{aggregate_sources, project_name, project_root, CompilationInput, OutputDefault};
use osprey_project::{AssembledProject, ProjectError};
use std::path::Path;

/// How a project at a root becomes one program.
type Load = fn(&Path) -> Result<AssembledProject, Vec<ProjectError>>;

impl CompilationInput {
    /// Load a directory project or a path to its `osprey.toml` manifest.
    pub(crate) fn load_project(path: &str) -> Result<Self, Vec<ProjectError>> {
        Self::load_by(path, osprey_project::load_and_assemble)
    }

    /// [`Self::load_project`] for the list of its tests alone ([TESTING-LIST]).
    pub(crate) fn load_test_list(path: &str) -> Result<Self, Vec<ProjectError>> {
        Self::load_by(path, osprey_project::load_test_list)
    }

    fn load_by(path: &str, load: Load) -> Result<Self, Vec<ProjectError>> {
        let selected = Path::new(path);
        if selected.file_name().and_then(|name| name.to_str()) == Some("osprey.toml")
            && !selected.is_file()
        {
            return Err(vec![missing(selected)]);
        }
        let root = project_root(selected);
        let assembled = load(&root)?;
        let source = aggregate_sources(&assembled);
        let name = project_name(&root);
        Ok(Self::assembled(
            assembled,
            source,
            root.display().to_string(),
            OutputDefault::Project { root, name },
        ))
    }
}

fn missing(manifest: &Path) -> ProjectError {
    ProjectError {
        message: "manifest does not exist".to_string(),
        path: Some(manifest.to_path_buf()),
        line: None,
        column: None,
    }
}
