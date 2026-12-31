//! `--list-tests` answers what tests there are, and never pays for what only a
//! build needs to know ([TESTING-LIST], #1034).

use super::test_runner::write_in;
use super::{run_args, temp_dir, Out};
use std::path::{Path, PathBuf};

const MANIFEST: &str = "[project]\nname = \"rows\"\nsource_roots = [\".\"]\n\
dart_sources = [\"shared.dart\", \"rows.test.dart\"]\ndefault_namespace = \"rows\"\n\
entry = \"rows.test.dart\"\n[modules]\nallow_wildcard_imports = true\n";
/// `b` is a second name for `a`, which only the analysis of the whole project
/// refuses ([FLAVOR-DART-COLLECTION-ALIASES]).
const TWO_NAMES: &str =
    "// osprey: namespace=rows\n// osprey: module=Shared\nint doubled(int n) => n * 2;\n\
void renamed() {\n  final a = <int>[1];\n  final b = a;\n  b.add(2);\n  print(a);\n}\n";
const ONE_NAME: &str =
    "// osprey: namespace=rows\n// osprey: module=Shared\nint doubled(int n) => n * 2;\n\
void renamed() {\n  final a = <int>[1];\n  final b = [...a];\n  b.add(2);\n  print(a);\n}\n";
const SUITE: &str = "// osprey: namespace=rows\n// osprey: module=Main\nimport 'shared.dart';\n\
void main() {\n  test('doubles', () => expect(doubled(2), 4));\n\
  test('doubles again', () => expect(doubled(3), 6));\n}\n";
const REFUSAL: &str = "changing `b` here would not change the other variable";

fn project(name: &str, shared: &str) -> PathBuf {
    let dir = temp_dir(name);
    drop(write_in(&dir, "osprey.toml", MANIFEST));
    drop(write_in(&dir, "shared.dart", shared));
    drop(write_in(&dir, "rows.test.dart", SUITE));
    dir
}

fn on(path: &Path, mode: &str) -> Out {
    run_args(&[path.to_string_lossy().as_ref(), mode])
}

/// Both cases of [`SUITE`], each at its own line of its own file.
fn lists_both(listed: &Out) {
    assert_eq!(listed.code, Some(0), "{}", listed.stderr);
    let entries: Vec<&str> = listed.stdout.split("{\"name\":\"").skip(1).collect();
    assert_eq!(entries.len(), 2, "{}", listed.stdout);
    for (entry, wanted) in entries
        .iter()
        .zip(["doubles\",\"line\":5,", "doubles again\",\"line\":6,"])
    {
        assert!(entry.starts_with(wanted), "{entry}");
        assert!(entry.contains("rows.test.dart\""), "{entry}");
    }
}

#[test]
fn a_project_lists_its_tests_without_the_analysis_that_every_build_still_makes() {
    let dir = project("listing_shared", TWO_NAMES);
    lists_both(&on(&dir, "--list-tests"));
    lists_both(&on(&dir.join("osprey.toml"), "--list-tests"));
    for mode in ["--check", "--run", "--llvm", "--compile", "--symbols"] {
        on(&dir, mode).expect_rejected(&["shared.dart:7:", REFUSAL]);
    }
    run_args(&["test", dir.to_string_lossy().as_ref()]).expect_rejected(&[REFUSAL]);
}

#[test]
fn a_project_without_the_error_lists_the_same_tests_and_passes_the_check() {
    let dir = project("listing_copied", ONE_NAME);
    lists_both(&on(&dir, "--list-tests"));
    let checked = on(&dir, "--check");
    assert_eq!(checked.code, Some(0), "{}", checked.stderr);
}

#[test]
fn a_lone_dart_file_lists_its_tests_and_its_check_still_refuses() {
    let dir = temp_dir("listing_lone");
    let body =
        format!("{TWO_NAMES}void main() {{\n  test('alone', () => expect(doubled(2), 4));\n}}\n");
    let file = write_in(&dir, "lone.test.dart", &body);
    let listed = on(&file, "--list-tests");
    listed.expect_stdout(0, &["\"name\":\"alone\",\"line\":11,"], &[]);
    for mode in ["--check", "--run"] {
        on(&file, mode).expect_rejected(&[REFUSAL]);
    }
}

#[test]
fn listing_still_reports_what_cannot_be_read() {
    let dir = project(
        "listing_broken",
        "// osprey: namespace=rows\n// osprey: module=Shared\nint doubled(int n => n;\n",
    );
    let listed = on(&dir, "--list-tests");
    listed.expect_rejected(&["shared.dart:3:"]);
    assert!(!listed.stdout.contains("\"name\""), "{}", listed.stdout);
}
