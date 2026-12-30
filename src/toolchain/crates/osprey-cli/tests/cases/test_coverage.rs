//! What `osprey test --coverage` prints and writes.

use super::test_runner::{write_in, PASSING_TESTS};
use super::{run_args, temp_dir, Out};
use std::path::Path;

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
// does for an unwritable JSON path.
#[test]
fn test_subcommand_coverage_survives_lost_dumps_and_bad_json_paths() {
    let dir = temp_dir("suite_cov_lost");
    drop(write_in(&dir, "pass.test.osp", PASSING_TESTS));
    let lost = "extern fn _exit(code: int) -> Unit\ntest(\"lost\", fn() => _exit(3))\n";
    drop(write_in(&dir, "lost.test.osp", lost));
    let bogus = dir.join("no-such-dir").join("cov.json");
    let out = covered(&dir, &bogus);
    out.expect_stdout(1, &["# suites: 1 passed, 1 failed"], &[]);
    let said = &out.stderr;
    assert!(said.contains("no coverage dump"), "{said}");
    assert!(said.contains("cannot write coverage json"), "{said}");
}

// A type error stops every suite, so nothing is measured and no JSON is
// written, whether or not its path would do [TESTING-RED-STOPS].
#[test]
fn test_subcommand_coverage_survives_type_errors_and_bad_json_paths() {
    let dir = temp_dir("suite_cov_bad");
    drop(write_in(&dir, "pass.test.osp", PASSING_TESTS));
    let typed = "let n: int = \"nope\"\n";
    drop(write_in(&dir, "typebad.test.osp", typed));
    for json in [
        dir.join("no-such-dir").join("cov.json"),
        dir.join("cov.json"),
    ] {
        let out = covered(&dir, &json);
        let ran = ["ok 1", "# coverage"];
        out.expect_stdout(1, &["# suites: 0 passed, 1 failed"], &ran);
        assert!(out.stderr.contains("do not match"), "{}", out.stderr);
        assert!(!json.exists(), "coverage of a run in which nothing ran");
    }
}

fn covered(dir: &Path, json: &Path) -> Out {
    let (dir, json) = (dir.to_string_lossy(), json.to_string_lossy());
    run_args(&["test", &dir, "--coverage-json", &json, "--quiet"])
}
