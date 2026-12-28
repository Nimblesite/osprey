//! Every manifest in the repository gives `unexampled-export` the level its
//! kind calls for: the CLI and the language server both read it from
//! `ProjectConfig::lint_levels`. Implements [DOC-EXPORT-EXAMPLE-REQUIRED].

use osprey_project::ProjectConfig;
use osprey_types::{LintLevel, UNEXAMPLED_EXPORT};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The packages that have yet to fill their examples. This list only shrinks.
const UNFILLED: [&str; 2] = ["bounded", "overwatch"];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..")
}

/// Every tracked manifest of a project or a package, but the registry's sample data.
fn manifests() -> std::io::Result<Vec<PathBuf>> {
    let root = repository();
    let listed = Command::new("git")
        .args(["ls-files", "--", "osprey.toml", "**/osprey.toml"])
        .current_dir(&root)
        .output()?;
    let paths = String::from_utf8_lossy(&listed.stdout);
    let own = |path: &&str| !path.contains("/fixtures/manifests/");
    Ok(paths
        .lines()
        .filter(own)
        .map(|path| root.join(path))
        .collect())
}

#[test]
fn an_application_is_never_asked_for_examples_and_a_package_always_is() -> std::io::Result<()> {
    let (mut applications, mut packages) = (0, 0);
    for manifest in manifests()? {
        let levels = ProjectConfig::lint_levels(&manifest);
        let shown = manifest.display();
        let folder = manifest.parent().and_then(Path::file_name);
        let unfilled = UNFILLED.iter().any(|name| folder == Some(name.as_ref()));
        let shipped = shown.to_string().contains("/src/osprey/packages/");
        if !levels.package {
            applications += 1;
            assert_eq!(levels.level(UNEXAMPLED_EXPORT), LintLevel::Allow, "{shown}");
        } else if shipped && !unfilled {
            packages += 1;
            assert_eq!(levels.level(UNEXAMPLED_EXPORT), LintLevel::Deny, "{shown}");
        }
    }
    assert!(applications > 50, "{applications} applications");
    assert!(packages > 10, "{packages} packages");
    Ok(())
}
