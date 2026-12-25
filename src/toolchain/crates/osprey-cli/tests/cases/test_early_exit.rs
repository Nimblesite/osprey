//! A suite that ends before its plan fails, however the program got out
//! ([TESTING-EXIT], docs/specs/language/0027-TestingFramework.md).

use super::{finish, osprey, temp_dir, test_runner::write_in, Out};
use std::path::Path;

const LEAVE: &str = "extern fn exit(code: int) -> Unit\nextern fn _exit(code: int) -> Unit\n";
const ONE: &str = "test(\"one\", fn() => expect(1, 1))\n";
const TWO: &str = "test(\"two\", fn() => expect(2, 2))\n";
const PLAN: &str = "# tests=";

/// `osprey test` over one suite on `memory`.
fn suite(dir: &Path, name: &str, body: &str, memory: &str) -> Out {
    let file = write_in(dir, &format!("{name}.test.osp"), &format!("{LEAVE}{body}"));
    let mut command = osprey();
    let _ = command
        .arg("test")
        .arg(file)
        .arg(format!("--memory={memory}"));
    finish(&mut command)
}

#[test]
fn a_suite_that_exits_before_its_plan_fails_on_every_backend() {
    let dir = temp_dir("early-exit");
    let inside = format!("{ONE}test(\"two\", fn() => exit(0))\n");
    for memory in ["gc", "arc"] {
        for (name, body, finished) in [
            (
                "between",
                format!("{ONE}exit(0)\n{TWO}"),
                "1 finished test,",
            ),
            ("before", format!("exit(0)\n{ONE}"), "0 finished tests,"),
            ("inside", inside.clone(), "1 finished test,"),
            // The status asked for changes nothing: a suite answers 0 or 1.
            ("status", format!("{ONE}exit(3)\n"), "1 finished test,"),
        ] {
            let out = suite(&dir, name, &body, memory);
            out.expect_stdout(
                1,
                &[
                    &format!("# the program exited after {finished} before the end of the suite"),
                    "# suites: 0 passed, 1 failed",
                ],
                &[PLAN, "ok 2 - two"],
            );
        }
        let whole = suite(&dir, "whole", &format!("{ONE}{TWO}"), memory);
        whole.expect_stdout(
            0,
            &["ok 2 - two", "1..2", "# suites: 1 passed, 0 failed"],
            &["the program exited"],
        );
    }
}

/// The guard is the last exit handler to run, so an early exit still leaves its
/// ARC leak report and its coverage file.
#[test]
fn an_early_exit_keeps_the_leak_report_and_the_coverage_file() {
    let dir = temp_dir("early-reports");
    let file = write_in(&dir, "leave.test.osp", &format!("{LEAVE}{ONE}exit(0)\n"));
    let mut arc = osprey();
    let _ = arc
        .arg(&file)
        .args(["--run", "--quiet", "--memory=arc"])
        .env("OSPREY_ARC_DEBUG", "1");
    let out = finish(&mut arc);
    out.expect_stdout(1, &["the program exited after 1 finished test,"], &[PLAN]);
    out.expect_stderr(1, &["[osp-arc] exit: "], &[]);
    let dump = dir.join("hits.cov");
    let mut covered = osprey();
    let _ = covered
        .arg(&file)
        .args(["--run", "--quiet"])
        .env("OSPREY_TEST_COVERAGE_BUILD", "1")
        .env("OSPREY_COVERAGE", &dump);
    finish(&mut covered).expect_stdout(1, &["the program exited after 1"], &[PLAN]);
    assert!(
        dump.metadata().is_ok_and(|meta| meta.len() > 0),
        "no coverage"
    );
}

/// A forked child inherits the guard, so a command that cannot start must not
/// speak into the suite's output or fail it.
#[cfg(unix)]
#[test]
fn a_command_that_cannot_start_leaves_the_suite_alone() {
    let dir = temp_dir("absent-command");
    let body = "test(\"absent\", fn() => expect(match runArgv(\"/no-such-osprey-command\", [], \"\") {\n\
                    Success { value: _ } => \"ran\"\n\
                    Error { message: _ } => \"refused\"\n\
                }, \"refused\"))\n\
                test(\"absent folder\", fn() => expect(match runArgv(\"/bin/echo\", [\"hi\"], \"/no-such-osprey-folder\") {\n\
                    Success { value: _ } => \"ran\"\n\
                    Error { message: _ } => \"refused\"\n\
                }, \"refused\"))\n";
    for memory in ["gc", "arc"] {
        suite(&dir, "absent", body, memory).expect_stdout(
            0,
            &[
                "ok 1 - absent\nok 2 - absent folder\n1..2\n",
                "# suites: 1 passed, 0 failed",
            ],
            &["the program exited"],
        );
    }
}

/// `_exit` skips the binary's own guard, so only the runner can see it.
#[test]
fn the_runner_fails_a_clean_exit_that_printed_no_plan() {
    let dir = temp_dir("silent-exit");
    let out = suite(&dir, "silent", &format!("_exit(0)\n{ONE}"), "gc");
    out.expect_stdout(1, &["# suites: 0 passed, 1 failed"], &[PLAN]);
    out.expect_stderr(
        1,
        &["error: the suite ended after 0 finished tests, before the end of the suite"],
        &[],
    );
    // A program with no cases of its own is judged on its exit code.
    let golden = suite(&dir, "golden", "print(\"1888 passed, 0 failed\")\n", "gc");
    golden.expect_stdout(0, &["1888 passed", "# suites: 1 passed, 0 failed"], &[]);
    // Embedded TAP output printed inside a test cannot mask a later `_exit(0)`.
    let embedded = format!(
        "test(\"child\", fn() => print(\"1..1\\n# tests=1 passed=1 failed=0 skipped=0\"))\n\
         _exit(0)\n\
         {TWO}"
    );
    let masked = suite(&dir, "masked", &embedded, "gc");
    masked.expect_stdout(
        1,
        &["ok 1 - child", "# suites: 0 passed, 1 failed"],
        &["ok 2 - two"],
    );
    masked.expect_stderr(
        1,
        &["error: the suite ended after 1 finished test, before the end of the suite"],
        &[],
    );
}

/// A wasm32 module has no `exit` to call, so an uncaught exception is how a
/// suite ends early there: it exits non-zero, and a whole suite still passes.
#[cfg(unix)]
#[test]
fn a_suite_ended_by_an_uncaught_exception_fails_on_wasm32_and_natively() {
    let dir = temp_dir("early-throw");
    let host = super::doctests::wasi_host(&dir);
    let case = "  test(\"one\", () { expect(1, 1); });\n";
    let whole = write_in(
        &dir,
        "whole.test.dart",
        &format!("void main() {{\n{case}}}\n"),
    );
    let thrown = write_in(
        &dir,
        "thrown.test.dart",
        &format!("void main() {{\n{case}  throw Exception(\"early\");\n}}\n"),
    );
    let run = |file: &Path, target: &str| {
        let mut command = osprey();
        let _ = command
            .arg(file)
            .args(["--run", "--quiet", target])
            .env("OSPREY_WASM_RUN", &host);
        finish(&mut command)
    };
    for (target, status) in [
        ("--memory=gc", 255),
        ("--memory=arc", 255),
        // The host reports the module's 255 as its own failure.
        ("--target=wasm32", 1),
        ("--target=wasm32-direct", 1),
    ] {
        let early = run(&thrown, target);
        early.expect_stdout(status, &["ok 1 - one", "Unhandled exception:"], &["OK: "]);
        run(&whole, target).expect_stdout(0, &["ok 1 - one", "1..1"], &["Unhandled"]);
    }
}
