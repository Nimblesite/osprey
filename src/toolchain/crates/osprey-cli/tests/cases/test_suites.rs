//! The `test` subcommand over directories: parallelism, caching, scratch hygiene, coverage and broken suites.

use std::path::{Path, PathBuf};

#[cfg(unix)]
use super::test_runner::{
    assert_parallel_default_has_serial_escape, executable_script, parallel_probe_fixture,
    run_cache_probe, run_concurrency_probe, run_conformance_probe,
};
use super::test_runner::{write_in, FAILING_TESTS, PASSING_TESTS};
use super::{finish, osprey, read_text, run_args, run_file, run_source, temp_dir, temp_osp, HELLO};

#[test]
fn test_subcommand_runs_directories_and_files() {
    let dir = temp_dir("suite");
    drop(write_in(&dir, "pass.test.osp", PASSING_TESTS));
    drop(write_in(
        &dir,
        "fail.test.ospml",
        "test \"ml bad\" (\\() => check \"v\" 3 (1 + 1))\n",
    ));
    drop(write_in(&dir, "ignored.osp", HELLO));

    let o = run_args(&["test", dir.to_string_lossy().as_ref()]);
    o.expect_stdout(
        1,
        &[
            "# file:",
            "ok 1 - adds",
            "# check 'v' failed: expected 3, got 2",
            "# suites: 1 passed, 1 failed",
        ],
        &["v=hi"],
    );

    // A single file runs regardless of naming; --filter reaches the children.
    let single = write_in(&dir, "single.osp", FAILING_TESTS);
    let o = run_args(&[
        "test",
        single.to_string_lossy().as_ref(),
        "--filter",
        "good math",
        "--quiet",
    ]);
    o.expect_stdout(0, &["# suites: 1 passed, 0 failed"], &["# file:"]);
}

// [TESTING-PARALLEL] Independent suites compile concurrently by default, while
// configuration can force serial execution for constrained or diagnostic runs.
#[cfg(unix)]
#[test]
fn test_subcommand_parallel_default_has_serial_escape_hatch() {
    let dir = temp_dir("suite_parallel");
    let (probe, driver) = parallel_probe_fixture(&dir, &dir, &dir, "probe-cc.sh");
    assert_parallel_default_has_serial_escape(
        &probe,
        |jobs| run_concurrency_probe(&dir, &driver, jobs),
        "test suites compiled serially by default",
    );
}

#[cfg(unix)]
#[test]
fn conformance_corpus_parallel_default_has_serial_escape_hatch() {
    let root = temp_dir("conformance_parallel");
    let tests = root.join("src/osprey/tests");
    let bin = root.join("target/release");
    let (probe, _) = parallel_probe_fixture(&root, &tests, &bin, "osprey");
    assert_parallel_default_has_serial_escape(
        &probe,
        |jobs| run_conformance_probe(&root, jobs),
        "conformance suites ran serially by default",
    );
}

/// One cache probe run: the test subcommand succeeds and the counting
/// compiler driver has been invoked `count` times so far.
#[cfg(unix)]
fn probe_compiles(dir: &Path, driver: &Path, count: &str) {
    let probe = run_cache_probe(dir, driver);
    assert_eq!(probe.code, Some(0), "{}", probe.stderr);
    assert_eq!(read_text(&dir.join("cc-count")), count);
}

/// Every path left under `scratch`, which a clean run leaves empty.
fn leaked_paths(scratch: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(scratch)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect()
}

#[cfg(unix)]
#[test]
fn test_subcommand_reuses_unchanged_compiled_suites() {
    // [TESTING-NATIVE-CACHE] cached suites reuse compilation and linking;
    // untracked link directories still rebuild on every invocation.
    let dir = temp_dir("suite_cache");
    drop(write_in(&dir, "cached.test.osp", PASSING_TESTS));
    drop(write_in(
        &dir,
        "cached_http.test.osp",
        "let client = httpCreateClient(\"http://127.0.0.1:1\", 1) ?: -1\n\
         let closed = httpCloseClient(client) ?: -1\n\
         test(\"http client\", fn() => expect(closed, 0))\n",
    ));
    let linked = format!("// @link: m\n{PASSING_TESTS}");
    drop(write_in(&dir, "cached_link.test.osp", &linked));
    let custom_search = format!("// @linkdir: {}\n{PASSING_TESTS}", dir.display());
    drop(write_in(&dir, "uncached_linkdir.test.osp", &custom_search));
    let driver = executable_script(
        &dir,
        "counting-cc.sh",
        "#!/bin/sh\nprintf x >> \"$OSPREY_CC_COUNT\"\nexec clang \"$@\"\n",
    );

    // Three cached object/link pairs, plus one uncached combined invocation. Each of the four
    // lowerings runs clang once more, before it optimises [ARITH-CHECKED-INLINE-FIRST].
    probe_compiles(&dir, &driver, &"x".repeat(11));
    probe_compiles(&dir, &driver, &"x".repeat(13));
}

#[test]
fn native_suite_cache_keeps_gc_ir_out_of_arc() {
    let dir = temp_dir("suite_cache_memory");
    let fixture =
        super::repo_root().join("src/osprey/tests/regressions/effects/abort_vs_resume.test.osp");
    let golden = read_text(&fixture.with_extension("osp.expectedoutput"));
    for memory in ["gc", "arc", "arc"] {
        let mut command = osprey();
        let _ = command
            .arg(&fixture)
            .arg("--run")
            .arg(format!("--memory={memory}"))
            .env("OSPREY_TEST_CACHE_DIR", dir.join("cache"))
            .env("OSPREY_ARC_DEBUG", "1");
        let output = finish(&mut command);
        assert_eq!(output.code, Some(0), "{memory}: {}", output.stderr);
        assert_eq!(output.stdout, golden, "{memory}");
        if memory == "arc" {
            assert_eq!(output.stderr.matches("[osp-arc] exit:").count(), 1);
            assert!(
                output.stderr.contains("[osp-arc] exit: 0 live objects,"),
                "{}",
                output.stderr
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn run_removes_temporary_native_artifacts() {
    let dir = temp_dir("native_cleanup");
    let scratch = dir.join("scratch");
    drop(std::fs::create_dir_all(&scratch));
    let suite = write_in(&dir, "cleanup.test.osp", PASSING_TESTS);
    let mut cmd = osprey();
    let _ = cmd
        .args([suite.to_string_lossy().as_ref(), "--run", "--quiet"])
        .env("TMPDIR", &scratch)
        .env_remove("OSPREY_TEST_CACHE_DIR");
    let output = finish(&mut cmd);
    assert_eq!(output.code, Some(0), "{}", output.stderr);
    let leaked = leaked_paths(&scratch);
    assert!(leaked.is_empty(), "temporary artifacts leaked: {leaked:?}");
}

// [TESTING-CLI-RUN-SCRATCH] `--run` on a test file keeps relative output out of
// the caller's directory, in both flavors; an ordinary program still writes there.
#[test]
fn run_keeps_test_file_output_out_of_the_callers_directory() {
    const OUTPUT: &str = "relative_output.txt";
    let osp = "let saved = writeFile(\"relative_output.txt\", \"kept\")\n\
               match saved {\n    Success => print(\"saved\")\n    Error { message: _ } => print(\"failed\")\n}\n\
               match readFile(\"relative_output.txt\") {\n    Success => print(\"read\")\n    Error { message: _ } => print(\"lost\")\n}\n";
    let ospml = "saved = writeFile \"relative_output.txt\" \"kept\"\n\
                 match saved\n    Success _value => print \"saved\"\n    Error _message => print \"failed\"\n\
                 match readFile \"relative_output.txt\"\n    Success _value => print \"read\"\n    Error _message => print \"lost\"\n";
    for (name, body, leaves_output) in [
        ("suite.test.osp", osp, false),
        ("suite.test.ospml", ospml, false),
        ("program.osp", osp, true),
        ("program.ospml", ospml, true),
    ] {
        let dir = temp_dir(&format!("run_cwd_{}", name.replace('.', "_")));
        let caller = dir.join("caller");
        let scratch = dir.join("scratch");
        drop(std::fs::create_dir_all(&caller));
        drop(std::fs::create_dir_all(&scratch));
        let source = write_in(&dir, name, body);
        let mut cmd = osprey();
        let _ = cmd
            .args([source.to_string_lossy().as_ref(), "--run", "--quiet"])
            .current_dir(&caller)
            .env("TMPDIR", &scratch)
            .env_remove("OSPREY_TEST_CACHE_DIR");
        let output = finish(&mut cmd);
        assert_eq!(output.code, Some(0), "{name}: {}", output.stderr);
        assert_eq!(output.stdout, "saved\nread\n", "{name}");
        assert_eq!(caller.join(OUTPUT).exists(), leaves_output, "{name}");
        let leaked = leaked_paths(&scratch);
        assert!(leaked.is_empty(), "{name}: scratch leaked: {leaked:?}");
    }
}

// [TESTING-PROJECT-SUITE] A project suite's relative paths mean its own folder, wherever it is
// launched from and whether the folder or its manifest is named.
#[test]
fn project_suites_run_in_their_own_folder_wherever_they_are_launched() {
    let root = temp_dir("suite_project_cwd");
    let (project, elsewhere) = (root.join("suite"), root.join("elsewhere"));
    drop(std::fs::create_dir_all(&project));
    drop(std::fs::create_dir_all(&elsewhere));
    drop(write_in(
        &project,
        "osprey.toml",
        "[project]\nname = \"cwd_suite\"\nsource_roots = [\".\"]\nentry = \"main.osp\"\n",
    ));
    drop(write_in(&project, "fixture.txt", "beside the manifest"));
    drop(write_in(&project, "main.osp", "test(\"own folder\", fn() => expect(readFile(\"fixture.txt\") ?: \"lost\", \"beside the manifest\"))\n"));
    let manifest = project.join("osprey.toml");
    for (from, path) in [
        (&root, Path::new("suite")),
        (&root, Path::new("suite/osprey.toml")),
        (&project, Path::new(".")),
        (&project, Path::new("osprey.toml")),
        (&elsewhere, project.as_path()),
        (&elsewhere, manifest.as_path()),
    ] {
        for coverage in [None, Some("--coverage")] {
            let mut cmd = osprey();
            let _ = cmd.arg("test").arg(path).args(coverage).current_dir(from);
            let output = finish(&mut cmd);
            let run = format!("{} from {} {coverage:?}", path.display(), from.display());
            assert_eq!(
                output.code,
                Some(0),
                "{run}: {}{}",
                output.stdout,
                output.stderr
            );
            assert!(
                output.stdout.contains("ok 1 - own folder"),
                "{run}: {}",
                output.stdout
            );
            assert!(
                output.stdout.contains("# suites: 1 passed, 0 failed"),
                "{run}: {}",
                output.stdout
            );
        }
    }
}

// A compile-error suite fails the run; an empty discovery set is loud.
#[test]
fn test_subcommand_reports_broken_and_missing_suites() {
    let dir = temp_dir("suite_bad");
    drop(write_in(
        &dir,
        "broken.test.osp",
        "test(\"x\", fn() => expect(1)\n",
    ));
    let o = run_args(&["test", dir.to_string_lossy().as_ref()]);
    o.expect_stdout(1, &["# suites: 0 passed, 1 failed"], &[]);

    let empty = temp_dir("suite_empty");
    let o = run_args(&["test", empty.to_string_lossy().as_ref()]);
    o.expect_stderr(1, &["no test files found"], &[]);

    let o = run_args(&["test", "--filter"]);
    assert_eq!(o.code, Some(2), "{}", o.stderr);
    let o = run_args(&["test", "--nonsense"]);
    assert_eq!(o.code, Some(2), "{}", o.stderr);
    let o = run_args(&["test", "a", "b"]);
    assert_eq!(o.code, Some(2), "{}", o.stderr);
}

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

// A nested test() must not silently reshuffle counters: it fails the
// enclosing case loudly [TESTING-BUILTIN-TEST], and a zero-case run still
// prints its plan so a matchless filter is visible [TESTING-TAP].
#[test]
fn nested_tests_fail_loudly_and_zero_case_runs_keep_the_plan() {
    let nested = temp_osp(
        "tap_nested",
        "test(\"outer\", fn() => {\n    expect(1, 2)\n    test(\"inner\", fn() => expect(3, 3))\n})\n",
    );
    let o = run_file(&nested, &["--run"]);
    o.expect_stdout(
        1,
        &["# nested test 'inner' skipped", "not ok 1 - outer"],
        &[],
    );

    let prog = temp_osp("tap_nomatch", PASSING_TESTS);
    let mut cmd = osprey();
    let _ = cmd
        .arg(&prog)
        .arg("--run")
        .env("OSPREY_TEST_FILTER", "matches nothing");
    let o = finish(&mut cmd);
    o.expect_stdout(0, &["1..0", "# tests=0 passed=0 failed=0"], &[]);
}

// [TESTING-EQUALITY] an Error operand is a visible mismatch, never a blind
// payload read. `checkedAdd` is the value-level overflow spelling; `intDiv`
// returns a plain `int` under [ARITH-EFFECT], so it has no Error to render.
#[test]
fn error_result_assertions_render_the_error() {
    let o = run_source(
        "tap_err_result",
        "test(\"overflow\", fn() => expect(checkedAdd(9223372036854775807, 1), 2))\n",
        &["--run"],
    );
    o.expect_stdout(
        1,
        &[
            "# expect failed: expected 2, got Error({ kind: Overflow })",
            "not ok 1 - overflow",
        ],
        &[],
    );
}

fn free_loopback_port() -> std::io::Result<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

fn socket_twin_sources(port: u16) -> (String, String) {
    let osp = format!(
        "fn reply(_m: string, _p: string, _h: string, _b: string) = HttpResponse {{ status: 200, headers: \"Content-Type: text/plain\", contentType: \"text/plain\", streamFd: -1, isComplete: true, partialBody: \"ok\" }}\n\
         test(\"exclusive bind\", fn() => {{\n\
             let id = (httpCreateServer({port}, \"127.0.0.1\") ?: -1)\n\
             let ok = match httpListen(id, reply) {{\n\
                 Success => true\n\
                 Error {{ message: _ }} => false\n\
             }}\n\
             let _wait = sleep(1000)\n\
             let _done = (httpStopServer(id) ?: -1)\n\
             expect(ok, true)\n\
         }})\n"
    );
    let ospml = format!(
        "reply (_m, _p, _h, _b) = HttpResponse(status = 200, headers = \"Content-Type: text/plain\", contentType = \"text/plain\", streamFd = (0 - 1), isComplete = true, partialBody = \"ok\")\nbindExclusive () =\n    id = httpCreateServer {port} \"127.0.0.1\" ?: -1\n    ok = match httpListen id reply\n        Success _ => true\n        Error _ => false\n    _wait = sleep 1000\n    _done = httpStopServer id ?: -1\n    expect (ok, true)\ntest (\"exclusive bind\", bindExclusive)\n"
    );
    (osp, ospml)
}

// [TESTING-PARALLEL]: Default/ML twins share one loopback port so their LLVM IR
// and goldens stay identical; `osprey test` serializes socket-binding suites
// just as `run_test_corpus.sh` does, so parallel workers never collide on bind.
#[test]
fn test_subcommand_serializes_socket_binding_twins() -> std::io::Result<()> {
    let dir = temp_dir("suite_socket_twins");
    let (osp, ospml) = socket_twin_sources(free_loopback_port()?);
    drop(write_in(&dir, "twin.test.osp", &osp));
    drop(write_in(&dir, "twin.test.ospml", &ospml));
    let mut cmd = osprey();
    let _ = cmd
        .args(["test", dir.to_string_lossy().as_ref()])
        .env("OSPREY_TEST_JOBS", "2");
    let o = finish(&mut cmd);
    o.expect_stdout(
        0,
        &[
            "twin.test.osp",
            "twin.test.ospml",
            "# suites: 2 passed, 0 failed",
        ],
        &[],
    );
    Ok(())
}

/// A Python suite reporting through the testing package is judged by its process status (#656):
/// a failed check, or work its policy stopped, exits 1 and fails the suite under every runner.
#[test]
fn a_python_suite_with_a_failed_check_fails() {
    let root = temp_dir("check_run_status");
    let check =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../osprey/packages/testing/src/check.py");
    drop(write_in(&root, "check.py", &read_text(&check)));
    let manifest = "[project]\nname = \"checks\"\nentry = \"main.py\"\nsource_roots = [\".\"]\npython_sources = [\"check.py\", \"main.py\"]\ndefault_namespace = \"checks\"\n";
    drop(write_in(&root, "osprey.toml", manifest));
    let held = "Check.equal(\"held\", 1, 1)";
    let missed = "Check.equal(\"missed\", 1, 2)";
    let overflow = "Check.equal(\"overflow\", plus(9223372036854775807, 1), 0)";
    let path = root.to_string_lossy().into_owned();
    for (cases, code, report, verdict) in [
        (
            held.to_string(),
            0,
            "ok held\n1 passed, 0 failed\n",
            "1 passed, 0 failed",
        ),
        (
            missed.to_string(),
            1,
            "FAIL missed: got 1, want 2\n0 passed, 1 failed\n",
            "0 passed, 1 failed",
        ),
        (
            format!("{missed}, {held}"),
            1,
            "FAIL missed: got 1, want 2\nok held\n1 passed, 1 failed\n",
            "0 passed, 1 failed",
        ),
        (
            format!("{held}, {overflow}"),
            1,
            "suite stopped: integer overflow\n",
            "0 passed, 1 failed",
        ),
    ] {
        drop(write_in(
            &root,
            "main.py",
            &format!("# osprey: flavor=python\nfrom testing import Check\n\n\ndef plus(a, b):\n    return a + b\n\n\ndef main():\n    return Check.run(lambda: [{cases}])\n"),
        ));
        for memory in ["--memory=gc", "--memory=arc"] {
            let ran = run_args(&[&path, "--run", "--quiet", memory]);
            assert_eq!(ran.stdout, report, "{memory} {cases}: {}", ran.stderr);
            assert_eq!(ran.code, Some(code), "{memory} {cases}: {}", ran.stderr);
        }
        run_args(&["test", &path]).expect_stdout(
            code,
            &[report, &format!("# suites: {verdict}")],
            &[],
        );
    }
}
