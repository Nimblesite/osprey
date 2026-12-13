//! Project-suite coverage ([TESTING-PROJECT-SUITE], #291) belongs to its physical source files.

#![expect(
    clippy::expect_used,
    reason = "fixture setup and subprocess failures must fail these tests immediately"
)]

#[path = "common/repo_root.rs"]
mod repo_root;
use repo_root::repo_root;
#[path = "common/write_file.rs"]
mod write_file;
use write_file::write;
#[path = "../../testkit.rs"]
mod testkit;

use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "project_test_coverage/callback.rs"]
mod callback;

/// Every project-level check reports success or the failure that broke the fixture.
type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A covered run's process output together with the report it wrote.
type CoveredRun = Result<(std::process::Output, serde_json::Value), Box<dyn std::error::Error>>;

const MANIFEST: &str = "[project]\nname = \"covered\"\nsource_roots = [\"framework/src\", \"tests\"]\ndefault_namespace = \"app\"\nentry = \"tests/main.ospml\"\n";

/// `greet` runs under the suite; `shout` never does.
const CALC: &str = r#"namespace calc

(** Text helpers the suite exercises. *)
module Words
    (** Greet someone by name. *)
    export greet : string -> string
    greet name = "hi ${name}"

    (** Shout a word; no test calls it. *)
    export shout : string -> string
    shout word = "${word}!"
"#;

const MAIN: &str = r#"namespace app

import calc::Words

test "greets" (\() => expect (Words::greet "ann", "hi ann"))
"#;

/// A changed compiler or manifest must rebuild every cached stage.
#[cfg(unix)]
const REBUILD_ALL: &str = "changed compiler must invalidate every stage";

/// `Pick.get` runs once; `Pick.unused` never runs.
const STATIC_ARM: &str = "namespace calc;\nstatic effect Pick {\n    get: fn() -> int\n    unused: fn() -> int\n}\nmodule Words {\n    export fn greet(name) = {\n        handle static Pick {\n            get => 7\n            unused => 9\n        }\n        let chosen = perform Pick.get()\n        if chosen == 7 { \"hi ${name}\" } else { \"wrong\" }\n    }\n}\n";

fn project(name: &str) -> PathBuf {
    let root = testkit::scratch_dir(&format!("project_cov_{name}")).expect("scratch project");
    write(&root.join("osprey.toml"), MANIFEST);
    write(&root.join("framework/src/calc.ospml"), CALC);
    write(&root.join("tests/main.ospml"), MAIN);
    root
}

/// Deletes the fixture project and reports the test as passed.
fn finished(root: PathBuf) -> TestResult {
    std::fs::remove_dir_all(root)?;
    Ok(())
}

fn osprey_test(args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .current_dir(repo_root())
        .arg("test")
        .args(args)
        .output()
        .expect("run osprey test");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The `lines` table the report holds for the file ending in `suffix`, in
/// ascending line order.
fn file_lines(report: &serde_json::Value, suffix: &str) -> Vec<(u32, u64)> {
    let files = report["files"].as_object().expect("files object");
    let (_, entry) = files
        .iter()
        .find(|(path, _)| path.ends_with(suffix))
        .expect("the report covers the file");
    let lines = entry["lines"].as_object().expect("lines object");
    let mut rows: Vec<(u32, u64)> = lines
        .iter()
        .map(|(line, hits)| {
            let line = line.parse().expect("numeric line");
            (line, hits.as_u64().expect("numeric hits"))
        })
        .collect();
    rows.sort_unstable();
    rows
}

/// Asserts the file ending in `suffix` records every row in `rows`.
fn assert_rows(report: &serde_json::Value, suffix: &str, rows: &[(u32, u64)], label: &str) {
    let lines = file_lines(report, suffix);
    for row in rows {
        assert!(lines.contains(row), "{label} {row:?}: {lines:?}");
    }
}

fn coverage_report(root: &Path) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let bytes = std::fs::read(root.join("cov.json"))?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// Runs the suite with coverage JSON for `root`, asserting a clean exit.
fn run_coverage(root: &Path) -> (String, serde_json::Value) {
    let json = root.join("cov.json");
    let (code, stdout, stderr) = osprey_test(&[
        root.to_string_lossy().as_ref(),
        "--coverage-json",
        json.to_string_lossy().as_ref(),
    ]);
    assert_eq!(code, Some(0), "stdout={stdout}\nstderr={stderr}");
    (stdout, coverage_report(root).expect("valid coverage json"))
}

fn covered_run(root: &Path, memory: &str) -> CoveredRun {
    let output = cached_command(root, memory).output()?;
    assert!(output.status.success(), "{output:?}");
    if memory == "arc" {
        assert_memory_exit(&output.stderr, memory);
    }
    Ok((output, coverage_report(root)?))
}

#[test]
fn a_project_suite_reports_coverage_for_each_source_file() {
    let root = project("per_file");
    let (stdout, report) = run_coverage(&root);
    assert!(stdout.contains("ok 1 - greets"), "{stdout}");
    assert!(stdout.contains("# suites: 1 passed, 0 failed"), "{stdout}");
    for file in ["calc.ospml", "main.ospml"] {
        let row = |line: &str| line.starts_with("# coverage: ") && line.ends_with(file);
        let found = stdout.lines().any(row);
        assert!(found, "no per-file row for {file}: {stdout}");
    }
    assert!(stdout.contains("# coverage total: "), "{stdout}");

    // `greet` is defined on calc.ospml's own line 7 and runs once; `shout`,
    // on line 11, never runs. Flattened lines would land past the entry's.
    assert_eq!(file_lines(&report, "calc.ospml"), vec![(7, 1), (11, 0)]);
    assert_eq!(file_lines(&report, "main.ospml"), vec![(5, 1)]);

    // The suite named by its manifest, as the editor's Test Explorer names it,
    // reports the same rows against the same sources, never `osprey.toml`.
    let (code, stdout, stderr) = osprey_test(&[
        root.join("osprey.toml").to_string_lossy().as_ref(),
        "--coverage-json",
        root.join("cov.json").to_string_lossy().as_ref(),
    ]);
    assert_eq!(code, Some(0), "stdout={stdout}\nstderr={stderr}");
    let by_manifest = coverage_report(&root).expect("valid coverage json");
    assert_eq!(
        file_lines(&by_manifest, "calc.ospml"),
        vec![(7, 1), (11, 0)]
    );
    assert_eq!(file_lines(&by_manifest, "main.ospml"), vec![(5, 1)]);
    let files = by_manifest
        .get("files")
        .and_then(serde_json::Value::as_object)
        .expect("files object");
    assert!(
        !files.keys().any(|path| path.ends_with("osprey.toml")),
        "{by_manifest}"
    );
    drop(std::fs::remove_dir_all(&root));
}

/// `padding` comment lines naming `what`, so each source's code sits at its own line.
fn padded(namespace: &str, lines: usize, what: &str, module: &str) -> String {
    let padding = format!("// {what} padding\n").repeat(lines);
    format!("namespace {namespace}\n\n{padding}{module}")
}

/// #381: a project that mixes an absolute library root with relative roots
/// credits each hit to the file and line that ran it, the suite path typed
/// relative to the working directory. Attributed through another assembly
/// order, the application's hits landed on the library's comment lines.
#[test]
fn mixed_absolute_and_relative_roots_keep_hits_on_their_own_lines() -> TestResult {
    let root = testkit::scratch_dir("project_cov_mixed")?;
    let helpers = "module Helpers\n    export bump value = satAdd value 1\n";
    let flow = "module Flow\n    export next value = external::Helpers::bump value\n";
    write(
        &root.join("sdk/helpers.ospml"),
        &padded("external", 20, "library", helpers),
    );
    write(
        &root.join("app/src/flow.ospml"),
        &padded("example", 10, "application", flow),
    );
    write(
        &root.join("app/tests/main.ospml"),
        "namespace checks\n\ntest (\"cross-root call\", \\() => expect (example::Flow::next 4, 5))\n",
    );
    for library in [
        root.join("sdk").display().to_string().replace('\\', "\\\\"),
        "../../sdk".to_owned(),
    ] {
        write(
            &root.join("app/tests/osprey.toml"),
            &format!(
                "[project]\nname = \"mixed\"\nsource_roots = [\"{library}\", \"../src\", \".\"]\ndefault_namespace = \"checks\"\nentry = \"main.ospml\"\n"
            ),
        );
        let output = Command::new(env!("CARGO_BIN_EXE_osprey"))
            .current_dir(&root)
            .args(["test", "app/tests", "--coverage-json"])
            .arg(root.join("cov.json"))
            .output()?;
        assert!(output.status.success(), "{library}: {output:?}");
        let report = coverage_report(&root)?;
        assert_eq!(
            file_lines(&report, "helpers.ospml"),
            vec![(24, 1)],
            "{library}: {report}"
        );
        assert_eq!(
            file_lines(&report, "flow.ospml"),
            vec![(14, 1)],
            "{library}: {report}"
        );
        assert_eq!(
            file_lines(&report, "main.ospml"),
            vec![(3, 1)],
            "{library}: {report}"
        );
    }
    finished(root)
}

#[test]
fn a_project_suite_runs_without_coverage() {
    let root = project("plain");
    let (code, stdout, stderr) = osprey_test(&[root.to_string_lossy().as_ref()]);
    assert_eq!(code, Some(0), "stdout={stdout}\nstderr={stderr}");
    let file_row = format!("# file: {}", root.display());
    assert!(stdout.contains(&file_row), "{stdout}");
    assert!(stdout.contains("ok 1 - greets"), "{stdout}");
    drop(std::fs::remove_dir_all(&root));
}

#[test]
fn folded_module_alias_initialization_remains_in_source_coverage() -> TestResult {
    assert_alias_coverage("alias_top_level", &MAIN.replace("Words", "Facade"))?;
    assert_alias_coverage(
        "alias_main",
        "namespace app\nimport calc::Facade\nmain () = test \"greets\" (\\() => expect (Facade::greet \"ann\", \"hi ann\"))\n",
    )
}

/// Covers the `facade` module's alias initializer on its own source line 4.
fn assert_alias_coverage(name: &str, entry: &str) -> TestResult {
    let root = project(name);
    write(
        &root.join("framework/src/facade.ospml"),
        "namespace calc\nimport calc::Words\nmodule Facade\n    export greet = Words::greet\n",
    );
    write(&root.join("tests/main.ospml"), entry);
    let report = run_coverage(&root).1;
    assert_eq!(file_lines(&report, "facade.ospml"), vec![(4, 1)]);
    finished(root)
}

fn cached_command(root: &Path, memory: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_osprey"));
    let _ = command
        .current_dir(repo_root())
        .arg("test")
        .arg(root)
        .arg("--coverage-json")
        .arg(root.join("cov.json"))
        .arg(format!("--memory={memory}"))
        .env("OSPREY_TEST_CACHE_DIR", root.join("cache"))
        .env("OSPREY_ARC_DEBUG", "1");
    command
}

fn assert_memory_exit(stderr: &[u8], memory: &str) {
    let stderr = String::from_utf8_lossy(stderr);
    let prefix = format!("[osp-{memory}] exit:");
    let mut sentinels = stderr.lines().filter(|line| line.starts_with(&prefix));
    assert!(
        sentinels
            .next()
            .is_some_and(|line| line.starts_with(&format!("{prefix} 0 live objects,"))),
        "{stderr}"
    );
    assert!(sentinels.next().is_none(), "{stderr}");
}

fn cached_coverage(root: &Path, memory: &str) -> TestResult {
    let (output, report) = covered_run(root, memory)?;
    assert!(String::from_utf8_lossy(&output.stdout).contains("# suites: 1 passed, 0 failed"));
    assert_eq!(file_lines(&report, "calc.ospml"), vec![(7, 1), (11, 0)]);
    Ok(())
}

fn cache_artifacts(root: &Path) -> Result<Vec<PathBuf>, std::io::Error> {
    std::fs::read_dir(root.join("cache"))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect()
}

fn artifact_counts(root: &Path) -> Result<[usize; 3], std::io::Error> {
    let artifacts = cache_artifacts(root)?;
    Ok(["ll", "o", "out"].map(|suffix| {
        artifacts
            .iter()
            .filter(|path| path.extension().is_some_and(|ext| ext == suffix))
            .count()
    }))
}

fn assert_mode_namespaces(root: &Path, modes: &[&str]) -> TestResult {
    assert_eq!(artifact_counts(root)?, [modes.len(); 3]);
    let artifacts = cache_artifacts(root)?;
    for mode in modes {
        let prefix = format!("module-{mode}-");
        for suffix in ["ll", "o"] {
            assert_eq!(
                artifacts
                    .iter()
                    .filter(|path| {
                        path.extension().is_some_and(|ext| ext == suffix)
                            && path
                                .file_name()
                                .is_some_and(|name| name.to_string_lossy().starts_with(&prefix))
                    })
                    .count(),
                1,
                "{mode} must own its {suffix} artifact: {artifacts:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn allocator_runs_reuse_artifacts_only_in_their_own_memory_mode() -> TestResult {
    let root = project("separate_codegen");
    let modes = ["gc", "arc"];
    for memory in modes.into_iter().chain(modes) {
        cached_coverage(&root, memory)?;
    }
    assert_mode_namespaces(&root, &modes)?;
    finished(root)
}

#[test]
fn ownership_has_its_own_cached_ir_and_object_in_either_build_order() -> TestResult {
    for first in ["ownership", "gc"] {
        let root = project(&format!("ownership_cache_{first}"));
        let source = root.join("number.test.osp");
        write(&source, "print(7)\n");
        for memory in [first, "arc", "gc", "ownership", first] {
            let output = Command::new(env!("CARGO_BIN_EXE_osprey"))
                .arg(&source)
                .args(["--run", "--quiet", &format!("--memory={memory}")])
                .env("OSPREY_TEST_CACHE_DIR", root.join("cache"))
                .env("OSPREY_ARC_DEBUG", "1")
                .env("OSPREY_OWNERSHIP_DEBUG", "1")
                .output()?;
            assert!(output.status.success(), "{output:?}");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
                "7\n"
            );
            if memory != "gc" {
                assert_memory_exit(&output.stderr, memory);
            }
        }
        assert_mode_namespaces(&root, &["gc", "arc", "ownership"])?;
        finished(root)?;
    }
    Ok(())
}

#[test]
fn cached_codegen_cannot_replay_a_stale_success_after_source_changes() -> TestResult {
    let root = project("codegen_invalidation");
    cached_coverage(&root, "arc")?;
    let calc = CALC.replace("hi ${name}", "bye ${name}");
    write(&root.join("framework/src/calc.ospml"), &calc);
    for memory in ["arc", "gc"] {
        let failed = cached_command(&root, memory).output()?;
        assert!(!failed.status.success(), "stale success: {failed:?}");
        assert!(
            String::from_utf8_lossy(&failed.stdout).contains("not ok 1 - greets"),
            "{failed:?}"
        );
    }
    assert_eq!(artifact_counts(&root)?, [3, 3, 3]);
    finished(root)
}

fn static_arm_project() -> PathBuf {
    let root = project("static_arm_hits");
    drop(std::fs::remove_file(root.join("framework/src/calc.ospml")));
    write(&root.join("framework/src/calc.osp"), STATIC_ARM);
    root
}

#[test]
fn static_handler_arms_record_execution_and_keep_unused_arms_uncovered() -> TestResult {
    let root = static_arm_project();
    for memory in ["gc", "arc"] {
        let (_, report) = covered_run(&root, memory)?;
        let lines = file_lines(&report, "calc.osp");
        assert_eq!(lines.iter().find(|(line, _)| *line == 7), Some(&(7, 1)));
        assert_eq!(lines.iter().find(|(line, _)| *line == 9), Some(&(9, 1)));
        assert_eq!(lines.iter().find(|(line, _)| *line == 10), Some(&(10, 0)));
    }
    finished(root)
}

#[cfg(unix)]
fn install_driver(root: &Path, generation: usize) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let path = root.join("cache-cc");
    let head = "#!/bin/sh\nexec clang \"$@\"\n# ";
    std::fs::write(&path, format!("{head}{}\n", "x".repeat(generation)))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

#[cfg(unix)]
fn run_driver(root: &Path) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    let search = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(
        std::iter::once(root.to_path_buf()).chain(std::env::split_paths(&search)),
    )?;
    Ok(cached_command(root, "gc")
        .env("PATH", path)
        .env("OSPREY_CC", "cache-cc")
        .output()?)
}

#[cfg(unix)]
#[test]
fn a_compiler_resolved_from_path_invalidates_all_cached_artifacts_when_changed() -> TestResult {
    let root = project("compiler_identity");
    for generation in [1, 2] {
        install_driver(&root, generation)?;
        let output = run_driver(&root)?;
        assert!(output.status.success(), "{output:?}");
        assert_eq!(artifact_counts(&root)?, [generation; 3], "{REBUILD_ALL}");
    }
    finished(root)
}

/// Python fixture for the `answer` handler; `dynamic` uses `@effect`/`@handler`.
fn handler_project(name: &str, dynamic: bool) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = project(name);
    std::fs::remove_file(root.join("framework/src/calc.ospml"))?;
    std::fs::remove_file(root.join("tests/main.ospml"))?;
    let prefix = if dynamic { "@" } else { "@static_" };
    write(
        &root.join("osprey.toml"),
        "[project]\nname = \"static-covered\"\nsource_roots = [\"framework/src\", \"tests\"]\npython_sources = [\"framework/src/caps.py\", \"framework/src/reader.py\", \"tests/main.py\"]\ndefault_namespace = \"fixture\"\nentry = \"tests/main.py\"\n",
    );
    write(
        &root.join("framework/src/caps.py"),
        &format!(
            "# osprey: flavor=python\n# osprey: namespace=fixture\n# osprey: module=Caps\n__all__ = [\"Read\"]\n{prefix}effect\nclass Read:\n    def value() -> int: ...\n    def unused() -> int: ...\n"
        ),
    );
    write(
        &root.join("framework/src/reader.py"),
        &format!(
            "# osprey: flavor=python\n# osprey: namespace=fixture\n# osprey: module=Reader\nfrom fixture.Caps import Read\n__all__ = [\"answer\"]\n\n{prefix}handler(Read)\nclass answer:\n    def value():\n        return 7\n    def unused():\n        return 99\n"
        ),
    );
    write(
        &root.join("tests/main.py"),
        "# osprey: flavor=python\nfrom fixture import Reader\nfrom fixture.Caps import Read\ndef main():\n    print(Reader.answer(lambda: perform(Read.value())))\n",
    );
    Ok(root)
}

fn assert_handler_coverage(root: &Path, memory: &str) -> TestResult {
    let (output, report) = covered_run(root, memory)?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.lines().any(|line| line == "7"), "{output:?}");
    assert_rows(
        &report,
        "reader.py",
        &[(8, 1), (9, 1), (10, 1), (11, 0), (12, 0)],
        "missing or incorrect handler coverage",
    );
    Ok(())
}

fn branch_project() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = handler_project("python_branch_lines", false)?;
    write(
        &root.join("framework/src/reader.py"),
        "# osprey: flavor=python\n# osprey: namespace=fixture\n# osprey: module=Reader\n__all__ = [\"choose\", \"unused\", \"pick\"]\ndef choose(flag):\n    if flag:\n        return 1\n    else:\n        return 2\ndef unused():\n    return 99\ndef pick(r):\n    match r:\n        case Success(value=v):\n            return v\n        case Error(message=m):\n            return m\n",
    );
    write(
        &root.join("tests/main.py"),
        "# osprey: flavor=python\nfrom fixture import Reader\ndef main():\n    print(Reader.choose(True))\n    print(Reader.pick(Success(value=\"3\")))\n",
    );
    Ok(root)
}

fn assert_branch_rows(root: &Path, memory: &str) -> TestResult {
    let (_, report) = covered_run(root, memory)?;
    assert_rows(
        &report,
        "reader.py",
        &[(5, 1), (6, 1), (7, 1), (9, 0)],
        "missing branch/return",
    );
    assert_rows(
        &report,
        "reader.py",
        &[(10, 0), (11, 0), (15, 1), (17, 0)],
        "missing branch/return",
    );
    assert!(file_lines(&report, "main.py").contains(&(3, 1)));
    Ok(())
}

#[test]
fn python_coverage_counts_selected_returns_and_retains_untaken_branches() -> TestResult {
    let root = branch_project()?;
    for memory in ["gc", "arc"] {
        assert_branch_rows(&root, memory)?;
    }
    finished(root)
}

fn handler_coverage_suite(name: &str, dynamic: bool) -> TestResult {
    let root = handler_project(name, dynamic)?;
    for memory in ["gc", "arc"] {
        assert_handler_coverage(&root, memory)?;
    }
    finished(root)
}

#[test]
fn static_handler_arm_coverage_records_execution_and_retains_unused_arms() -> TestResult {
    handler_coverage_suite("static_handler_coverage", false)
}

#[test]
fn dynamic_handler_coverage_counts_execution_instead_of_registration() -> TestResult {
    handler_coverage_suite("dynamic_handler_coverage", true)
}

fn namespace_project() -> PathBuf {
    let root = project("manifest_cache_identity");
    let calc = CALC.replace("namespace calc\n", "");
    write(&root.join("framework/src/calc.ospml"), &calc);
    let main = MAIN
        .replace("namespace app\n", "")
        .replace("import calc::Words\n", "");
    write(&root.join("tests/main.ospml"), &main);
    root
}

/// Rewrites the manifest's `default_namespace` to `namespace`.
fn select_namespace(root: &Path, namespace: &str) {
    let declaration = format!("default_namespace = \"{namespace}\"");
    let manifest = MANIFEST.replace("default_namespace = \"app\"", &declaration);
    write(&root.join("osprey.toml"), &manifest);
}

#[test]
fn manifest_namespace_changes_invalidate_codegen_even_when_source_text_is_unchanged() -> TestResult
{
    let root = namespace_project();
    for (generation, namespace) in [(1, "app"), (2, "alternate")] {
        select_namespace(&root, namespace);
        drop(covered_run(&root, "gc")?);
        assert_eq!(artifact_counts(&root)?, [generation; 3]);
    }
    finished(root)
}

fn assert_native_arm_rows(root: &Path, memory: &str, flavor: &str) -> TestResult {
    let (_, report) = covered_run(root, memory)?;
    let lines = file_lines(&report, &format!("calc.{flavor}"));
    let selected = if flavor == "osp" { 4 } else { 5 };
    for row in [(selected, 1), (selected + 1, 0)] {
        assert!(lines.contains(&row), "missing match arm {row:?}: {lines:?}");
    }
    Ok(())
}

#[test]
fn native_match_coverage_keeps_untaken_arms_in_both_flavors() -> TestResult {
    for (flavor, source) in [
        (
            "osp",
            "namespace calc;\nmodule Words {\nexport fn greet(name) = match name {\n\"ann\" => \"hi ${name}\"\n_ => \"unused\"\n}\n}\n",
        ),
        (
            "ospml",
            "namespace calc\nmodule Words\n    export greet name =\n        match name\n            \"ann\" => \"hi ${name}\"\n            _ => \"unused\"\n",
        ),
    ] {
        let root = project(&format!("match_arm_{flavor}"));
        std::fs::remove_file(root.join("framework/src/calc.ospml"))?;
        write(&root.join(format!("framework/src/calc.{flavor}")), source);
        for memory in ["gc", "arc"] {
            assert_native_arm_rows(&root, memory, flavor)?;
        }
        finished(root)?;
    }
    Ok(())
}
