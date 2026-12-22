use std::process::Command;

/// One run's answer, whatever ran it: success, the exact `expected` stdout,
/// and a clean teardown for either tracked heap.
pub(crate) fn assert_run(output: &std::process::Output, expected: &str, label: &str, memory: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    // A Dart program that reports an uncaught exception exits 255, as `dart run` does (#864).
    let code = if expected.contains("Unhandled exception:\n") {
        255
    } else {
        0
    };
    assert_eq!(output.status.code(), Some(code), "{label}: {stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
        expected,
        "{label}: {stderr}"
    );
    if matches!(memory, "arc" | "ownership") {
        assert_clean(&stderr, memory);
    }
}

pub(crate) fn assert_clean(stderr: &str, memory: &str) {
    let prefix = format!("[osp-{memory}] exit: ");
    let reports: Vec<&str> = stderr
        .lines()
        .filter_map(|line| line.strip_prefix(&prefix))
        .collect();
    assert_eq!(
        reports.len(),
        1,
        "missing or duplicate {memory} exit report: {stderr}"
    );
    assert!(
        reports
            .first()
            .is_some_and(|report| report.starts_with("0 live objects, ")),
        "{memory} retained live objects: {stderr}"
    );
}

pub(crate) fn runtime_environment(command: &mut Command, memory: &str) {
    if memory == "arc" {
        let _ = command.env("OSPREY_ARC_DEBUG", "1");
    } else {
        let _ = command.env_remove("OSPREY_ARC_DEBUG");
    }
    if memory == "ownership" {
        let _ = command.env("OSPREY_OWNERSHIP_DEBUG", "1");
    } else {
        let _ = command.env_remove("OSPREY_OWNERSHIP_DEBUG");
    }
}
