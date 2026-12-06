//! Discovery lists a project's sources in one order on every OS, whichever way the root is spelled.
//! A Windows canonical root carries the verbatim prefix `\\?\`, under which joining a source root
//! such as `../lib` resolves its `..`; the sources then sorted by their resolved folders, unlike
//! every other OS, and the program was assembled in another order. Implements [PROJECT-SOURCES].

#[path = "../../../testkit.rs"]
mod testkit;

use osprey_project::discover;
use std::path::{Path, PathBuf};

const MANIFEST: &str = "[project]\nname = \"app\"\nsource_roots = [\".\", \"../zlib\", \"../lib\"]\nentry = \"main.osp\"\n";

fn fixture(name: &str) -> std::io::Result<PathBuf> {
    let root = testkit::scratch_dir(&format!("source_order_{name}"))?;
    for folder in ["app", "lib", "zlib"] {
        std::fs::create_dir_all(root.join(folder))?;
    }
    std::fs::write(root.join("app/osprey.toml"), MANIFEST)?;
    for file in [
        "app/main.osp",
        "app/b.osp",
        "lib/a.osp",
        "lib/m.osp",
        "zlib/z.osp",
    ] {
        std::fs::write(root.join(file), "print(\"x\")\n")?;
    }
    Ok(root)
}

// Each discovered source as its folder and file name, in discovery order.
fn listed(root: &Path) -> std::io::Result<Vec<String>> {
    let (_, paths) = discover(root)
        .map_err(|errors| std::io::Error::other(format!("discovery failed: {errors:?}")))?;
    Ok(paths.iter().map(|path| named(path)).collect())
}

fn named(path: &Path) -> String {
    let text = |name: Option<&std::ffi::OsStr>| {
        name.map_or_default(|name| name.to_string_lossy().into_owned())
    };
    format!(
        "{}/{}",
        text(path.parent().and_then(Path::file_name)),
        text(path.file_name())
    )
}

#[test]
fn a_canonical_root_lists_its_sources_in_the_order_a_written_root_does() -> std::io::Result<()> {
    let root = fixture("canonical")?;
    let written = root.join("app");
    let canonical = std::fs::canonicalize(&written)?;
    // Sources reached through `..` come first, by the root as the manifest spells it, then the project's own.
    let expected = [
        "lib/a.osp",
        "lib/m.osp",
        "zlib/z.osp",
        "app/b.osp",
        "app/main.osp",
    ];
    assert_eq!(listed(&written)?, expected, "written root");
    assert_eq!(
        listed(&canonical)?,
        expected,
        "canonical root {}",
        canonical.display()
    );
    let again = listed(&canonical)?;
    assert_eq!(again, expected, "a second discovery is the same");
    std::fs::remove_dir_all(&root)
}

/// A source root the manifest lists but the disk lacks is the manifest's error: it names the
/// root as written and says how to fix it, in plain words, never a bare OS error
/// [PROJECT-SOURCES]. A sibling checkout that lacks another repository's folder hit this
/// with "level.ospml: No such file or directory (os error 2)" on every file of the project.
#[test]
fn a_missing_source_root_is_named_in_the_manifest_with_its_remedy() -> std::io::Result<()> {
    for (name, missing) in [
        ("missing_file", "../kernel/src/level.ospml"),
        ("missing_folder", "../absent"),
        ("missing_nested", "gone/src"),
    ] {
        let root = fixture(name)?;
        let manifest = format!("[project]\nname = \"app\"\nsource_roots = [\".\", \"{missing}\"]\nentry = \"main.osp\"\n");
        std::fs::write(root.join("app/osprey.toml"), manifest)?;
        let errors = discover(&root.join("app")).err().unwrap_or_default();
        let [error] = errors.as_slice() else {
            return Err(std::io::Error::other(format!(
                "{name}: one error expected, got {errors:?}"
            )));
        };
        let expected = format!("The source root `{missing}` in osprey.toml does not exist. Remove it from `source_roots`, or create it.");
        assert_eq!(error.message, expected, "{name}");
        assert_eq!(
            error.path.as_deref().and_then(Path::file_name),
            Some(std::ffi::OsStr::new("osprey.toml")),
            "{name}: {error:?}"
        );
        assert!(
            !error.message.contains("os error"),
            "{name}: {}",
            error.message
        );
        std::fs::remove_dir_all(&root)?;
    }
    Ok(())
}
