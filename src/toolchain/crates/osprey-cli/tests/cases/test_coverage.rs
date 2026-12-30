//! What `osprey test --coverage` prints and writes.

use super::test_runner::{write_in, PASSING_TESTS};
use super::{run_args, temp_dir};

// [TESTING-COVERAGE-CLI][TESTING-COVERAGE-JSON] --coverage instruments each
// suite and prints per-file and total line rates; --coverage-json also writes
// the merged machine-readable report the editor integration consumes.
#[test]
fn test_subcommand_coverage_reports_lines_and_writes_json() {
    let dir = temp_dir("suite_cov");
    drop(write_in(&dir, "pass.test.osp", PASSING_TESTS));
    let json = dir.join("cov.json");
    let o = run_args(&[
        "test",
        dir.to_string_lossy().as_ref(),
        "--coverage-json",
        json.to_string_lossy().as_ref(),
    ]);
    o.expect_stdout(0, &["# coverage: ", "# coverage total: "], &[]);
    let report = std::fs::read_to_string(&json).expect("coverage json");
    assert!(report.starts_with("{\"files\":{"), "{report}");
    assert!(report.contains("pass.test.osp"), "{report}");
    assert!(report.contains("\"lines\":{"), "{report}");

    // --quiet drops the per-file rows but keeps the aggregate.
    let o = run_args(&[
        "test",
        dir.to_string_lossy().as_ref(),
        "--coverage",
        "--quiet",
    ]);
    o.expect_stdout(0, &["# coverage total: "], &["# coverage: "]);
}

// A suite that ends before its dump is reported and the run keeps going, as it
// does for an unwritable JSON path. A type error stops every suite instead, so
// nothing is measured [TESTING-RED-STOPS].
#[test]
fn test_subcommand_coverage_survives_lost_dumps_and_bad_json_paths() {
    let dir = temp_dir("suite_cov_bad");
    drop(write_in(&dir, "pass.test.osp", PASSING_TESTS));
    drop(write_in(
        &dir,
        "lost.test.osp",
        "extern fn _exit(code: int) -> Unit\ntest(\"lost\", fn() => _exit(3))\n",
    ));
    let bogus = dir.join("no-such-dir").join("cov.json");
    let o = run_args(&[
        "test",
        dir.to_string_lossy().as_ref(),
        "--coverage-json",
        bogus.to_string_lossy().as_ref(),
        "--quiet",
    ]);
    o.expect_stdout(1, &["# suites: 1 passed, 1 failed"], &[]);
    assert!(o.stderr.contains("no coverage dump"), "{}", o.stderr);
    assert!(
        o.stderr.contains("cannot write coverage json"),
        "{}",
        o.stderr
    );

    drop(write_in(
        &dir,
        "typebad.test.osp",
        "let n: int = \"nope\"\n",
    ));
    let json = dir.join("cov.json");
    let path = dir.to_string_lossy().into_owned();
    let red = run_args(&["test", &path, "--coverage-json", &json.to_string_lossy()]);
    red.expect_stdout(
        1,
        &["# suites: 0 passed, 1 failed"],
        &["ok 1", "# coverage"],
    );
    assert!(red.stderr.contains("do not match"), "{}", red.stderr);
    assert!(!json.exists(), "coverage of a run in which nothing ran");
}
