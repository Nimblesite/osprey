//! Tests of how `osprey test` reads its arguments and starts a suite.

use super::*;

#[cfg(unix)]
#[test]
fn suite_command_closes_stdin_so_input_cannot_hang_on_a_terminal() {
    let mut command = Command::new("sh");
    let _ = command.args(["-c", "read line"]);
    close_stdin(&mut command);

    let output = command.output().expect("stdin probe");
    assert!(
        !output.status.success(),
        "suite children must receive EOF rather than reading terminal input"
    );
}

#[test]
fn parse_reads_path_filter_and_quiet_and_rejects_junk() {
    let ok = parse(&[
        "suite".to_string(),
        "--filter".to_string(),
        "adds".to_string(),
        "--quiet".to_string(),
    ])
    .expect("valid opts");
    assert_eq!(ok.path, "suite");
    assert_eq!(ok.filter.as_deref(), Some("adds"));
    assert!(ok.quiet);
    assert!(!ok.coverage);
    assert!(ok.memory.is_none());

    assert_eq!(parse(&[]).expect("default").path, ".");
    assert!(parse(&["--filter".to_string()]).is_err());
    assert!(parse(&["--bogus".to_string()]).is_err());
    assert!(parse(&["a".to_string(), "b".to_string()]).is_err());
}

#[test]
fn memory_backend_is_single_mode_and_optional() {
    let default = parse(&[]).expect("compiler default");
    assert!(default.memory.is_none());

    for memory in ["ownership", "gc", "arc"] {
        let opts = parse(&[format!("--memory={memory}")]).expect("valid memory backend");
        assert_eq!(opts.memory.as_deref(), Some(memory));
    }
    assert!(parse(&["--memory=bogus".to_string()]).is_err());

    let default_command = suite_command(Path::new("suite.test.osp"), Phase::Run, None, None, None)
        .expect("default suite command");
    assert!(!default_command
        .get_args()
        .any(|arg| arg.to_string_lossy().starts_with("--memory=")));

    let gc_command = suite_command(
        Path::new("suite.test.osp"),
        Phase::Run,
        None,
        None,
        Some("gc"),
    )
    .expect("GC suite command");
    assert!(gc_command
        .get_args()
        .any(|arg| arg == std::ffi::OsStr::new("--memory=gc")));
}

// [TESTING-CLI-RUN]: a suite is executed, not reviewed. 169e5496 restored
// the warning pass under `--quiet`, and on the 22k-line package client that
// pass costs about 1,850 s against 40 s without, which hung both package
// manager CI jobs for 66 minutes until their timeout. Warnings go to stderr
// and never reach a suite's oracle, so every child skips them.
#[test]
fn suite_command_skips_the_warning_pass() {
    let command = suite_command(Path::new("suite.test.osp"), Phase::Run, None, None, None)
        .expect("suite command");
    assert!(
        command
            .get_args()
            .any(|arg| arg == std::ffi::OsStr::new("--no-warnings")),
        "{command:?}"
    );
}

// [TESTING-COVERAGE-CLI]: --coverage turns instrumentation on;
// --coverage-json implies it and captures the output path.
#[test]
fn parse_reads_coverage_flags() {
    let plain = parse(&["--coverage".to_string()]).expect("coverage");
    assert!(plain.coverage);
    assert!(plain.coverage_json.is_none());

    let json =
        parse(&["--coverage-json".to_string(), "cov.json".to_string()]).expect("coverage json");
    assert!(json.coverage);
    assert_eq!(json.coverage_json.as_deref(), Some("cov.json"));
    assert!(parse(&["--coverage-json".to_string()]).is_err());
}
