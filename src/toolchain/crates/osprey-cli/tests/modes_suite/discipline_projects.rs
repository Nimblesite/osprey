//! A project that marks a module `// osprey: types=passthrough` builds and runs
//! through the real `osprey` binary whichever way it names the checker
//! ([TYPES-DISCIPLINE-REGISTRY]): a `path` dependency, or the release the
//! package client installed under `.osprey/packages`. The checker, not HM,
//! rejects a broken module, and a checker whose source roots cannot be read
//! is a discipline error naming its manifest.

#![expect(
    clippy::expect_used,
    reason = "test assertions: a failed scratch copy is a test failure, not a production panic"
)]

use super::{repo_root::repo_root, testkit};

use std::path::{Path, PathBuf};
use std::process::Command;

const BROKEN_EXPORT: &str = "    export broken () = 1 + \"x\"\n";

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create copy");
    for entry in std::fs::read_dir(from).expect("list fixture").flatten() {
        let (source, name) = (entry.path(), entry.file_name());
        if name == ".osprey" {
            continue;
        }
        if source.is_dir() {
            copy_tree(&source, &to.join(&name));
        } else {
            let _bytes = std::fs::copy(&source, to.join(&name)).expect("copy fixture file");
        }
    }
}

fn fixture(name: &str) -> PathBuf {
    repo_root()
        .join("src/osprey/examples/disciplines")
        .join(name)
}

/// The round-trip project and its checker, side by side in a fresh directory.
fn workspace(tag: &str) -> PathBuf {
    let dir = testkit::scratch_dir(&format!("discipline_{tag}")).expect("scratch dir");
    copy_tree(&fixture("roundtrip"), &dir.join("roundtrip"));
    copy_tree(&fixture("passthrough"), &dir.join("passthrough"));
    dir
}

fn osprey(project: &Path, mode: &str) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(project)
        .args([mode, "--memory=gc"])
        .output()
        .expect("run osprey");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn edit(path: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(path).expect("read manifest");
    assert!(text.contains(from), "{} lacks {from}", path.display());
    std::fs::write(path, text.replace(from, to)).expect("write manifest");
}

const PATH_DEPENDENCY: &str = "\"@osprey/passthrough\" = { path = \"../passthrough\" }";

#[test]
fn a_path_dependency_checker_runs_the_round_trip_and_rejects_a_planted_type_error() {
    let dir = workspace("path");
    let project = dir.join("roundtrip");
    let expected = std::fs::read_to_string(project.join("expectedoutput")).expect("golden");
    let (code, stdout, stderr) = osprey(&project, "--run");
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, expected, "the disciplined module runs unchanged");
    assert!(
        project.join(".osprey").is_dir(),
        "the checker build is cached"
    );
    let (again, rerun, _) = osprey(&project, "--run");
    assert_eq!(
        (again, rerun),
        (Some(0), expected),
        "a cached checker gives the same run"
    );
    let count = project.join("src/count.ospml");
    let mut text = std::fs::read_to_string(&count).expect("read module");
    text.push_str(BROKEN_EXPORT);
    std::fs::write(&count, text).expect("plant error");
    let (code, stdout, stderr) = osprey(&project, "--check");
    assert_ne!(
        code,
        Some(0),
        "a planted type error is never accepted: {stdout}"
    );
    testkit::shows(
        &stderr,
        &["count.ospml:20:25: passthrough/check: The types `string` and `int` do not match."],
    );
    drop(std::fs::remove_dir_all(dir));
}

#[test]
fn an_installed_checker_release_runs_like_a_path_dependency_and_is_not_compiled_as_source() {
    let dir = workspace("installed");
    let project = dir.join("roundtrip");
    let release = project.join(".osprey/packages/@osprey/passthrough/1.0.0");
    copy_tree(&dir.join("passthrough"), &release);
    std::fs::remove_dir_all(dir.join("passthrough")).expect("remove path checker");
    let versioned = "\"@osprey/passthrough\" = { version = \"1.0.0\" }";
    edit(&project.join("osprey.toml"), PATH_DEPENDENCY, versioned);
    let expected = std::fs::read_to_string(project.join("expectedoutput")).expect("golden");
    let (code, stdout, stderr) = osprey(&project, "--run");
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(
        stdout, expected,
        "the installed checker accepts the same module"
    );
    assert!(!stderr.contains("discipline-error"), "stderr: {stderr}");
    drop(std::fs::remove_dir_all(dir));
}

#[test]
fn a_checker_whose_source_roots_cannot_be_read_is_a_discipline_error_naming_its_manifest() {
    let dir = workspace("roots");
    let project = dir.join("roundtrip");
    let manifest = dir.join("passthrough/src/osprey.toml");
    for broken in ["[project\nname =", "[project]\nsource_roots = 7\n"] {
        std::fs::write(&manifest, broken).expect("write checker manifest");
        let (code, stdout, stderr) = osprey(&project, "--check");
        assert_eq!(code, Some(1), "stdout: {stdout}");
        testkit::shows(
            &stderr,
            &[
                "count.ospml: discipline-error: checker `@osprey/passthrough` of discipline `passthrough` cannot read the source roots of",
                "passthrough/src/osprey.toml: ",
            ],
        );
    }
    drop(std::fs::remove_dir_all(dir));
}
