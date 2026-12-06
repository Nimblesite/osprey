//! Shared runtime and ownership assertions for effect-contract tests.

use std::process::Command;

pub(crate) fn execute(
    name: &str,
    extension: &str,
    source: &str,
    memory: &str,
) -> std::io::Result<std::process::Output> {
    // One directory for every test of this process, never cleared: parallel
    // tests write into it together and each removes its own file.
    let directory =
        std::env::temp_dir().join(format!("osprey_effect_execution_{}", std::process::id()));
    std::fs::create_dir_all(&directory)?;
    let path = directory.join(format!("{name}_{memory}.{extension}"));
    std::fs::write(&path, source)?;
    let output = execute_path(&path, memory);
    drop(std::fs::remove_file(&path));
    output
}

pub(crate) fn execute_path(
    path: &std::path::Path,
    memory: &str,
) -> std::io::Result<std::process::Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_osprey"));
    let _ = command
        .arg(path)
        .args(["--run", &format!("--memory={memory}")]);
    runtime_environment(&mut command, memory);
    command.output()
}

pub(crate) fn assert_flavored_output(name: &str, extension: &str, source: &str, expected: &str) {
    for memory in ["gc", "arc"] {
        let result = execute(name, extension, source, memory);
        assert!(result.is_ok(), "compiler execution failed: {result:?}");
        let Ok(output) = result else { return };
        assert_run(
            &output,
            expected,
            &format!("{name}/{extension}/{memory}"),
            memory,
        );
    }
}

/// One run's answer, whatever ran it: success, the exact `expected` stdout,
/// and — under ARC — a clean teardown.
pub(crate) fn assert_run(output: &std::process::Output, expected: &str, label: &str, memory: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{label}: {stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected,
        "{label}: {stderr}"
    );
    if memory == "arc" {
        assert_arc_clean(&stderr);
    }
}

pub(crate) fn assert_arc_clean(stderr: &str) {
    let reports: Vec<&str> = stderr
        .lines()
        .filter_map(|line| line.strip_prefix("[osp-arc] exit: "))
        .collect();
    assert_eq!(
        reports.len(),
        1,
        "missing or duplicate ARC exit report: {stderr}"
    );
    assert!(
        reports
            .first()
            .is_some_and(|report| report.starts_with("0 live objects, ")),
        "ARC retained live objects: {stderr}"
    );
}

pub(crate) fn runtime_environment(command: &mut Command, memory: &str) {
    if memory == "arc" {
        let _ = command.env("OSPREY_ARC_DEBUG", "1");
    } else {
        let _ = command.env_remove("OSPREY_ARC_DEBUG");
    }
}
