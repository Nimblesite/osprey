//! The `test` subcommand ([TESTING-FRAMEWORK]): TAP output, filters, listing, verdicts and skips.

use super::{finish, osprey, run_args, run_file, run_source, temp_dir, temp_osp, Out, HELLO};
#[cfg(unix)]
use super::{repo_root, set_mode};
use std::path::Path;
use std::path::PathBuf;
#[cfg(unix)]
use std::process::Command;

// --- testing framework (docs/specs/language/0027-TestingFramework.md) ---------------

pub(super) const PASSING_TESTS: &str = "test(\"adds\", fn() => expect(1 + 1, 2))\n\
test(\"labeled\", fn() => check(\"sum\", 4, 2 + 2))\n";

pub(super) const FAILING_TESTS: &str = "test(\"bad math\", fn() => expect(1 + 1, 3))\n\
test(\"good math\", fn() => expect(2 + 2, 4))\n\
test(\"wrong error\", fn() => expectError(checkedMul(4294967296, 4294967296), ArithFault { kind: DivideByZero }))\n\
test(\"not an error\", fn() => expectError(checkedAdd(1, 2), ArithFault { kind: Overflow }))\n\
type MathError = DivZero | OverLimit { by: int }\n\
type Point = { x: int, tag: string }\n\
fn ratio(n) = if n > 9 { Failure { error: OverLimit { by: n } } } else { Success { value: n } }\n\
test(\"typed payloads\", fn() => {\n\
    expectError(ratio(12), DivZero)\n\
    expectError(ratio(1), DivZero)\n\
    expectError(if 1 > 0 { Failure { error: OverLimit { by: 3 } } } else { Success { value: 1 } }, OverLimit { by: 4 })\n\
    expect(Point { x: 1, tag: \"a\" }, Point { x: 2, tag: \"a\" })\n\
    expect([DivZero, OverLimit { by: 1 }], [DivZero])\n\
    check(\"nested\", [ratio(12)], [ratio(3)])\n\
})\n";

/// Write `body` to `<dir>/<name>` and return the path.
pub(super) fn write_in(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    drop(std::fs::write(&path, body));
    path
}

/// Run the `test` subcommand over `dir`.
fn test_dir(dir: &Path) -> Out {
    run_args(&["test", dir.to_string_lossy().as_ref()])
}

/// A suite run's exit `status` and the stderr line it must carry.
fn assert_status_stderr(out: &Out, status: i32, needle: &str) {
    assert_eq!(out.code, Some(status), "{}\n{}", out.stdout, out.stderr);
    assert!(out.stderr.contains(needle), "{}", out.stderr);
}

#[cfg(unix)]
pub(super) fn executable_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let script = write_in(dir, name, body);
    set_mode(&script, 0o755);
    script
}

#[cfg(unix)]
const CONCURRENCY_PROBE_SCRIPT: &str = "#!/bin/sh\nmarker=\"$OSPREY_PARALLEL_PROBE/worker-$$\"\n\
         : > \"$marker\"\n\
         max=500\n\
         if [ \"${OSPREY_TEST_JOBS:-}\" = \"1\" ]; then max=25; fi\n\
         i=0\n\
         while [ ! -e \"$OSPREY_PARALLEL_PROBE/overlap\" ] && [ \"$i\" -lt \"$max\" ]; do\n\
           count=$(find \"$OSPREY_PARALLEL_PROBE\" -name 'worker-*' | wc -l)\n\
           if [ \"$count\" -gt 1 ]; then : > \"$OSPREY_PARALLEL_PROBE/overlap\"; break; fi\n\
           sleep 0.01\n\
           i=$((i + 1))\n\
         done\n\
         rm -f \"$marker\"\nexit 1\n";

#[cfg(unix)]
pub(super) fn parallel_probe_fixture(
    root: &Path,
    tests: &Path,
    bin: &Path,
    driver_name: &str,
) -> (PathBuf, PathBuf) {
    let probe = root.join("probe");
    for dir in [tests, bin, &probe] {
        drop(std::fs::create_dir_all(dir));
    }
    drop(write_in(tests, "one.test.osp", PASSING_TESTS));
    drop(write_in(tests, "two.test.osp", PASSING_TESTS));
    let driver = executable_script(bin, driver_name, CONCURRENCY_PROBE_SCRIPT);
    (probe, driver)
}

/// Applies the `OSPREY_TEST_JOBS` override when `jobs` is given.
#[cfg(unix)]
fn apply_jobs(cmd: &mut Command, jobs: Option<&str>) {
    if let Some(value) = jobs {
        let _ = cmd.env("OSPREY_TEST_JOBS", value);
    }
}

/// `osprey test <dir> --quiet` with the probe `driver` as the C compiler: the
/// shared base of the concurrency and cache probes, which differ only in the
/// env each pins beside it.
#[cfg(unix)]
fn probe_cmd(dir: &Path, driver: &Path) -> Command {
    let mut cmd = osprey();
    let _ = cmd
        .args(["test", dir.to_string_lossy().as_ref(), "--quiet"])
        .env("OSPREY_CC", driver);
    cmd
}

#[cfg(unix)]
pub(super) fn run_concurrency_probe(dir: &Path, driver: &Path, jobs: Option<&str>) -> Out {
    let mut cmd = probe_cmd(dir, driver);
    let _ = cmd.env("OSPREY_PARALLEL_PROBE", dir.join("probe"));
    apply_jobs(&mut cmd, jobs);
    finish(&mut cmd)
}

#[cfg(unix)]
pub(super) fn run_conformance_probe(root: &Path, jobs: Option<&str>) -> Out {
    let mut cmd = Command::new("zsh");
    let _ = cmd
        .arg(repo_root().join("src/toolchain/crates/run_test_corpus.sh"))
        .arg("default")
        .current_dir(repo_root())
        .env("OSPREY_ROOT", root)
        .env("OSPREY_PARALLEL_PROBE", root.join("probe"));
    apply_jobs(&mut cmd, jobs);
    finish(&mut cmd)
}

#[cfg(unix)]
pub(super) fn assert_parallel_default_has_serial_escape(
    probe: &Path,
    mut run: impl FnMut(Option<&str>) -> Out,
    failure: &str,
) {
    let parallel = run(None);
    assert_eq!(parallel.code, Some(1), "{}", parallel.stderr);
    let overlap = probe.join("overlap");
    assert!(overlap.exists(), "{failure}");
    drop(std::fs::remove_file(&overlap));
    let serial = run(Some("1"));
    assert_eq!(serial.code, Some(1), "{}", serial.stderr);
    assert!(!overlap.exists(), "OSPREY_TEST_JOBS=1 was not serial");
}

#[cfg(unix)]
pub(super) fn run_cache_probe(dir: &Path, driver: &Path) -> Out {
    let mut cmd = probe_cmd(dir, driver);
    let _ = cmd
        .env("OSPREY_CC_COUNT", dir.join("cc-count"))
        .env("OSPREY_TEST_CACHE_DIR", dir.join("cache"));
    finish(&mut cmd)
}

// [TESTING-BUILTIN-TEST][TESTING-BUILTIN-EXPECT][TESTING-BUILTIN-CHECK]
// [TESTING-RUNTIME][TESTING-TAP][TESTING-EXIT] a test binary reports TAP and
// exits by outcome.
#[test]
fn test_builtins_emit_tap_and_exit_status() {
    let o = run_source("tap_pass", PASSING_TESTS, &["--run"]);
    o.expect_stdout(
        0,
        &["ok 1 - adds", "1..2", "# tests=2 passed=2 failed=0"],
        &[],
    );

    let o = run_source("tap_fail", FAILING_TESTS, &["--run"]);
    o.expect_stdout(
        1,
        &[
            "# expect failed: expected 3, got 2",
            "not ok 1 - bad math",
            "ok 2 - good math",
            // [TESTING-BUILTIN-EXPECT-ERROR] a different message and a Success both fail.
            "# expect failed: expected Failure({ kind: DivideByZero }), got Failure({ kind: Overflow })",
            "not ok 3 - wrong error",
            "# expect failed: expected Failure({ kind: Overflow }), got Success",
            "not ok 4 - not an error",
            // [TESTING-EQUALITY] records, unions, lists and typed payloads
            // show both rendered values.
            "# expect failed: expected Failure(DivZero), got Failure(OverLimit { by: 12 })",
            "# expect failed: expected Failure(DivZero), got Success",
            "# expect failed: expected Failure(OverLimit { by: 4 }), got Failure(OverLimit { by: 3 })",
            "# expect failed: expected { x: 2, tag: \"a\" }, got { x: 1, tag: \"a\" }",
            "# expect failed: expected [DivZero], got [DivZero, OverLimit { by: 1 }]",
            "nested' failed: expected [Failure(OverLimit { by: 12 })], got [Success(3)]",
            "not ok 5 - typed payloads",
            "# tests=5 passed=1 failed=4",
        ],
        &[],
    );
}

// [TESTING-FILTER] the env var exact-matches one case; others skip silently.
#[test]
fn test_filter_env_selects_one_case() {
    let prog = temp_osp("tap_filter", FAILING_TESTS);
    let mut cmd = osprey();
    let _ = cmd
        .arg(&prog)
        .arg("--run")
        .env("OSPREY_TEST_FILTER", "good math");
    let o = finish(&mut cmd);
    o.expect_stdout(0, &["ok 1 - good math", "1..1"], &["bad math"]);
}

// [TESTING-LIST] static discovery lists literal names with positions and
// skips dynamic names; a testless file lists as [].
#[test]
fn list_tests_reports_literal_cases_as_json() {
    let o = run_source(
        "list_tests",
        "let name = \"dyn\"\ntest(\"first\", fn() => expect(1, 1))\ntest(name, fn() => expect(1, 1))\n",
        &["--list-tests"],
    );
    assert_eq!(o.code, Some(0), "{}", o.stderr);
    assert_eq!(
        o.stdout.trim(),
        "[{\"name\":\"first\",\"line\":2,\"column\":1}]"
    );

    let o = run_source("list_none", HELLO, &["--list-tests"]);
    assert_eq!(o.stdout.trim(), "[]");
}

// [TESTING-DOC] a `///` block above a case travels through `--list-tests` as
// `summary` (the Test Explorer's inline description) and `doc` (the hover
// markdown); an undocumented case emits neither key.
#[test]
fn list_tests_carries_case_documentation() {
    let o = run_source(
        "list_tests_docs",
        "fn add(a, b) = a + b\n\
         /// Addition is commutative.\n\
         ///\n\
         /// # Parameters\n\
         /// - left: the first addend\n\
         ///\n\
         /// # Since\n\
         /// 0.3\n\
         test(\"commutes\", fn() => expect(add(1, 2), add(2, 1)))\n\
         test(\"bare\", fn() => expect(1, 1))\n",
        &["--list-tests"],
    );
    assert_eq!(o.code, Some(0), "{}", o.stderr);
    let out = o.stdout.trim();
    assert!(
        out.contains("\"summary\":\"Addition is commutative.\""),
        "{out}"
    );
    assert!(out.contains("**Parameters**"), "sections render: {out}");
    assert!(
        out.contains("- `left` \\u2014 the first addend")
            || out.contains("- `left` — the first addend"),
        "{out}"
    );
    assert!(out.contains("**Since**"), "{out}");
    // The case's own line, not the doc block's first line.
    assert!(out.contains("\"name\":\"commutes\",\"line\":9"), "{out}");
    // The undocumented case keeps the bare three-key shape.
    assert!(
        out.contains("{\"name\":\"bare\",\"line\":10,\"column\":1}"),
        "{out}"
    );
    // Whatever the content, the whole array must be a single JSON line the
    // extension can JSON.parse.
    assert!(!out.trim_end().contains('\n'), "one line of JSON: {out}");

    // The ML twin lowers the `(** … *)` form to the same wire shape.
    let ml_dir = temp_dir("list_tests_docs_ml");
    let ml = write_in(
        &ml_dir,
        "docs.test.ospml",
        "add a b = a + b\n\
         (** Addition is commutative. *)\n\
         test \"commutes\" (\\() => check \"c\" (add 1 2) (add 2 1))\n",
    );
    let o = run_file(&ml, &["--list-tests"]);
    assert_eq!(o.code, Some(0), "{}", o.stderr);
    assert!(
        o.stdout
            .contains("\"summary\":\"Addition is commutative.\""),
        "{}",
        o.stdout
    );
}

const OWNED_NAMES: &str = "namespace observe;\n\nmodule Names {\n    /// A service id as a heading.\n    export fn title(name) = \"Svc ${name}\"\n}\n";

const OWNED_SUITE: &str = "namespace observe;\n\nimport observe::Names::{title}\n\n\
test(\"titles prefix the id\", fn() => expect(title(\"api\"), \"Svc api\"))\n\
test(\"titles keep the id\", fn() => expect(title(\"db\"), \"Svc db\"))\n";

/// A nested test project reaching its code through `../src`, as an app's
/// `tests/osprey.toml` does; `other.test.osp` fails, so a file run that swept
/// it up would go red.
fn owned_suite_project() -> (PathBuf, PathBuf) {
    let root = temp_dir("owned_suite");
    for dir in ["src", "tests"] {
        drop(std::fs::create_dir_all(root.join(dir)));
    }
    drop(write_in(
        &root,
        "osprey.toml",
        "[project]\nname = \"app\"\nsource_roots = [\"src\"]\ndefault_namespace = \"observe\"\n",
    ));
    drop(write_in(&root.join("src"), "names.osp", OWNED_NAMES));
    let tests = root.join("tests");
    drop(std::fs::remove_file(tests.join("other.test.osp")));
    drop(write_in(
        &tests,
        "osprey.toml",
        "[project]\nname = \"app-tests\"\nsource_roots = [\"../src\", \".\"]\ndefault_namespace = \"observe\"\n",
    ));
    drop(write_in(
        &tests,
        "other.test.osp",
        "namespace observe;\n\ntest(\"other file case\", fn() => expect(1, 2))\n",
    ));
    let suite = write_in(&tests, "domain.test.osp", OWNED_SUITE);
    (root, suite)
}

// [TESTING-LIST][TESTING-FILE-PROJECT] a test file one of its enclosing
// manifest's source roots lists is listed, run, filtered and tested against
// that project's code, at its own lines, without its sibling suites.
#[test]
fn a_test_file_in_a_project_lists_and_runs_against_the_project() {
    let (root, suite) = owned_suite_project();
    let listed = run_file(&suite, &["--list-tests"]);
    assert_eq!(listed.code, Some(0), "{}", listed.stderr);
    assert_eq!(
        listed.stdout.trim(),
        "[{\"name\":\"titles prefix the id\",\"line\":5,\"column\":1},\
         {\"name\":\"titles keep the id\",\"line\":6,\"column\":1}]"
    );
    run_file(&suite, &["--run"]).expect_stdout(
        0,
        &[
            "ok 1 - titles prefix the id",
            "ok 2 - titles keep the id",
            "1..2",
        ],
        &["other file case", "not ok"],
    );
    let mut filtered = osprey();
    let _ = filtered
        .arg(&suite)
        .arg("--run")
        .env("OSPREY_TEST_FILTER", "titles keep the id");
    finish(&mut filtered).expect_stdout(
        0,
        &["ok 1 - titles keep the id", "1..1"],
        &["prefix", "other file case"],
    );
    let file_suite = test_dir(&suite);
    file_suite.expect_stdout(0, &["# tests=2 passed=2 failed=0"], &["other file case"]);
    // The directory stays one project suite of every test source, whose two
    // top-level files leave its entry ambiguous ([TESTING-PROJECT-SUITE]).
    let whole = test_dir(&root.join("tests"));
    assert_eq!(whole.code, Some(1), "{}", whole.stdout);
    assert!(whole.stderr.contains("is ambiguous"), "{}", whole.stderr);
    // With an entry the directory is one project suite whose cases each name
    // the source that wrote them, at that file's own line
    // ([TESTING-PROJECT-SUITE]), so an editor can place them.
    let tests = root.join("tests");
    drop(std::fs::remove_file(tests.join("other.test.osp")));
    drop(write_in(
        &tests,
        "osprey.toml",
        "[project]\nname = \"app-tests\"\nsource_roots = [\"../src\", \".\"]\ndefault_namespace = \"observe\"\nentry = \"domain.test.osp\"\n",
    ));
    let project = run_file(&tests, &["--list-tests"]);
    assert_eq!(project.code, Some(0), "{}", project.stderr);
    let suite_file = |line: u32, name: &str| {
        let wanted = format!("\"name\":\"{name}\",\"line\":{line},\"column\":1,\"file\":");
        let entry = project
            .stdout
            .split('{')
            .find(|entry| entry.starts_with(&wanted));
        assert!(
            entry.is_some_and(|entry| entry.contains("domain.test.osp\"")),
            "{name} at line {line}: {}",
            project.stdout
        );
    };
    suite_file(5, "titles prefix the id");
    suite_file(6, "titles keep the id");
    assert!(!project.stdout.contains("\"line\":0"), "{}", project.stdout);
    drop(std::fs::remove_dir_all(root));
}

// [TESTING-CLI-RUN][TESTING-FILE-CONVENTION] the runner discovers
// *.test.osp{,ml} under a directory, streams TAP under headers, and aggregates
// the exit status.
/// [TESTING-SKIP-WARNING] a skipped case is never silent: `osprey test` echoes
/// every TAP `# SKIP` directive as a stderr warning naming the case and reason.
#[test]
fn test_subcommand_warns_on_every_skipped_case() {
    let dir = temp_dir("skip-warns");
    drop(write_in(
        &dir,
        "skips.test.osp",
        "type Verdict = Pass | Fail(string) | Skip(string)\n\
         test(\"parked case\", fn() => Skip(\"blocked on #123\"))\n\
         test(\"live case\", fn() => expect(1, 1))\n",
    ));
    let o = test_dir(&dir);
    o.expect_stdout(0, &["# SKIP blocked on #123"], &[]);
    assert!(
        o.stderr
            .contains("warning: test 'parked case' skipped: blocked on #123"),
        "{}",
        o.stderr
    );
    assert!(!o.stderr.contains("live case"), "{}", o.stderr);
}

/// [TESTING-VERDICT] `test` reports the states the program's OWN `Verdict`
/// declares. A payload-free `Skip`/`Fail` reports with no reason rather than
/// failing codegen on a binder the declaration never named, and a reasonless
/// skip still prints a bare `# SKIP` directive that the diagnostic path sees.
///
/// [TESTING-SKIP-REASON] and that reasonless skip is an ERROR: the TAP is
/// unchanged — the case still reports skipped, not failed — but the runner
/// fails the suite, because a hole in coverage nobody wrote a cause for is a
/// defect rather than a debt someone chose.
#[test]
fn a_verdict_declaring_payload_free_states_reports_each_of_them() {
    let dir = temp_dir("verdict-bare");
    drop(write_in(
        &dir,
        "bare.test.osp",
        "type Verdict = Pass | Fail | Skip\n\
         test(\"parked\", fn() => Skip)\n\
         test(\"green\", fn() => Pass)\n",
    ));
    let o = test_dir(&dir);
    o.expect_stdout(
        1,
        &[
            "ok 1 - parked # SKIP\n",
            "ok 2 - green\n",
            "# tests=2 passed=1 failed=0 skipped=1",
        ],
        &[],
    );
    assert!(
        o.stderr
            .contains("error: test 'parked' skipped with no reason; every skip must name one"),
        "{}",
        o.stderr
    );
    assert!(
        !o.stderr.contains("warning: test 'parked'"),
        "an unexplained skip is an error, never also a warning: {}",
        o.stderr
    );
}

/// [TESTING-SKIP-REASON] a skip that NAMES a reason stays a warning and keeps
/// the suite green — the two strengths are decided by the reason alone, not by
/// whether the `Verdict` declaration gives `Skip` a payload at all.
/// Writes one `Skip`-verdict suite `file` in a fresh `tag` dir and runs it;
/// `reason` is the only varying input of the case.
fn run_skip_case(tag: &str, file: &str, reason: &str) -> Out {
    let dir = temp_dir(tag);
    drop(write_in(
        &dir,
        file,
        &format!(
            "type Verdict = Pass | Fail(string) | Skip(string)\n\
             test(\"parked\", fn() => Skip(\"{reason}\"))\n"
        ),
    ));
    test_dir(&dir)
}

#[test]
fn a_reasoned_skip_warns_while_an_unexplained_one_fails_the_suite() {
    let green = run_skip_case("skip-reasoned", "ok.test.osp", "blocked on #123");
    assert_status_stderr(&green, 0, "warning: test 'parked' skipped: blocked on #123");

    // The SAME declaration with an empty reason is the error case: the author
    // had somewhere to write the cause and left it blank.
    let red = run_skip_case("skip-blank", "blank.test.osp", "");
    assert_status_stderr(&red, 1, "error: test 'parked' skipped with no reason");
    assert!(
        red.stdout.contains("# suites: 0 passed, 1 failed"),
        "{}",
        red.stdout
    );
}

/// [TESTING-VERDICT] the payload is read per state, not per union: a `Verdict`
/// that gives `Fail` a reason and `Skip` none reports both correctly.
#[test]
fn a_verdict_may_give_one_state_a_reason_and_another_none() {
    let dir = temp_dir("verdict-mixed");
    drop(write_in(
        &dir,
        "mixed.test.osp",
        "type Verdict = Pass | Fail(string) | Skip\n\
         test(\"parked\", fn() => Skip)\n\
         test(\"broken\", fn() => Fail(\"expected 3\"))\n",
    ));
    let o = test_dir(&dir);
    o.expect_stdout(
        1,
        &[
            "ok 1 - parked # SKIP\n",
            "# fail: expected 3",
            "not ok 2 - broken",
        ],
        &[],
    );
}

/// [TESTING-VERDICT] a `Verdict` state `test` has no report primitive for is
/// rejected by name, not by a binder error from a pattern nobody wrote.
#[test]
fn a_verdict_state_test_cannot_report_is_rejected_by_name() {
    let o = run_source(
        "verdict_extra_state",
        "type Verdict = Pass | Fail(string) | Skip(string) | Todo(string)\n\
         test(\"case\", fn() => Pass)\n",
        &["--run"],
    );
    o.expect_rejected(&["Todo", "Verdict"]);
}
