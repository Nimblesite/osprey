//! An arm that catches a failure without naming it is advice ([ERR-MATCH]).

use super::{accepted, run_file, temp_dir, temp_osp};

const IMPLICIT_FAILURE: &str = "This arm can catch `Error { message: _ }` without explicitly handling it. Match the failure explicitly, with a payload field.";

/// [ERR-MATCH] Catching a failure with a wildcard arm is advice: the program
/// builds and runs, and only the project's own level or
/// `--warnings-as-errors` refuses it.
#[test]
fn an_arm_that_catches_a_failure_implicitly_is_a_warning_in_every_flavor() {
    let sources = [
        ("main.osp", "fn read(r: Result<int, string>) = match r {\n    Success { value } => value\n    _ => 7\n}\nprint(read(parseInt(\"x\")))\n"),
        ("main.ospml", "read (r: Result<int, string>) = match r\n    Success value => value\n    _ => 7\nprint (read (parseInt \"x\"))\n"),
        ("main.py", "# osprey: flavor=python\ndef read(r: Result[int, str]):\n    match r:\n        case Success(value=v):\n            return v\n        case _:\n            return 7\nprint(read(parseInt(\"x\")))\n"),
    ];
    for (name, source) in sources {
        let root = temp_dir(&format!("implicit_failure_{}", name.replace('.', "_")));
        let script = root.join(name);
        std::fs::write(&script, source).expect("write the wildcard match");
        let warned = format!("warning: {IMPLICIT_FAILURE}");
        let summary = "1 warning (implicit-failure)";
        run_file(&script, &["--check"]).expect_stderr(0, &[&warned, summary], &["error:"]);
        assert_eq!(
            accepted(&script, "--run", &["--quiet"]).stdout.trim(),
            "7",
            "{name}"
        );
        run_file(&script, &["--check", "--warnings-as-errors"])
            .expect_rejected(&[&warned, summary]);

        let manifest = root.join("osprey.toml");
        for (level, code, reported) in [
            ("allow", 0, None),
            ("info", 0, Some("info: ")),
            ("deny", 1, Some("error: ")),
        ] {
            std::fs::write(
                &manifest,
                format!("[project]\nname = \"app\"\n[lints]\nimplicit-failure = \"{level}\"\n"),
            )
            .expect("configure the implicit-failure lint");
            let result = run_file(&script, &["--check"]);
            assert_eq!(result.code, Some(code), "{name} {level}: {}", result.stderr);
            let shown = reported.map(|prefix| format!("{prefix}{IMPLICIT_FAILURE}"));
            assert_eq!(
                result.stderr.contains(IMPLICIT_FAILURE),
                shown.is_some(),
                "{name} {level}: {}",
                result.stderr
            );
            assert!(
                shown.is_none_or(|text| result.stderr.contains(&text)),
                "{name} {level}: {}",
                result.stderr
            );
        }
    }
}

/// A missing arm is still an error: only an arm that covers the failure warns.
#[test]
fn a_match_with_no_arm_for_the_failure_stays_an_error() {
    let script = temp_osp(
        "missing_failure_arm",
        "fn read(r: Result<int, string>) -> int = match r {\n    Success { value } => value\n}\nprint(read(parseInt(\"x\")))\n",
    );
    let refused = run_file(&script, &["--check"]);
    refused.expect_rejected(&["Error"]);
    assert!(!refused.stderr.contains("warning:"), "{}", refused.stderr);
}

/// Every pattern form that can hide a failure warns once, and still answers
/// correctly under each memory strategy.
#[test]
fn every_pattern_form_that_hides_a_failure_warns_and_runs() {
    let script = temp_osp(
        "implicit_failure_forms",
        include_str!("../fixtures/implicit_failure.ospo"),
    );
    let checked = run_file(&script, &["--check"]);
    checked.expect_stderr(
        0,
        &[
            "can catch `{ flag: false, r: Error { message: _ }, .. }` without",
            "can catch `{ flag: true, r: Error { message: _ } }` without",
            "can catch `Error { message: _ }` without",
            "can catch `Full { inner: Error { message: _ } }` without",
            "can catch `[Error { message: _ }, ..._]` without",
            "12:3  warning: The Result `other` is never checked.",
            "22:3  warning: The Result `head` is never checked.",
            "22:3  warning: The pattern binding `tail` is never used.",
            "9 warnings (implicit-failure, unused-pattern-binding, unused-result)",
        ],
        &["error:"],
    );
    let caught = checked
        .stderr
        .matches("without explicitly handling it")
        .count();
    assert_eq!(caught, 6, "{}", checked.stderr);
    for memory in ["--memory=gc", "--memory=arc"] {
        let ran = accepted(&script, "--run", &["--quiet", memory]);
        assert_eq!(
            ran.stdout.trim(),
            "open=0 annot=0 adt=0 list=0 bare=0",
            "{memory}"
        );
    }
}

/// A failure declared in a module is named as its author wrote it.
#[test]
fn a_hidden_case_from_a_module_keeps_its_source_name() {
    let script = temp_osp(
        "implicit_failure_module",
        "namespace app;\nmodule Store {\n    export type LoadError = NotFound { at: int } | Parse { at: int }\n}\nfn read(r: Result<int, Store::LoadError>) = match r {\n    Success { value } => value\n    Error { message: Store::NotFound { _ } } => 1\n    Error { message: _ } => 2\n}\nprint(read(Error { message: Store::Parse { at: 3 } }))\n",
    );
    run_file(&script, &["--check"]).expect_stderr(
        0,
        &["can catch `Error { message: app::Store::Parse { at: _ } }` without explicitly handling it. Name each reachable case of the inspected failure payload."],
        &["__osp_", "error:"],
    );
    assert_eq!(accepted(&script, "--run", &["--quiet"]).stdout.trim(), "2");
}
