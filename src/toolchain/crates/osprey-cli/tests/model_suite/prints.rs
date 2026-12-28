//! A program run for real, compared line by line with what a model expects.
use crate::bounded_program::run_within_budget;

/// Runs `source` under both memory managers and compares every line it prints
/// with `expected`. Under ARC a freed value is overwritten at once, and
/// nothing may be alive at the end.
pub(crate) fn assert_prints(name: &str, source: &str, expected: &[String]) {
    for memory in ["gc", "arc"] {
        assert_prints_under(memory, name, source, expected);
    }
}

/// [`assert_prints`] for one `--memory`.
pub(crate) fn assert_prints_under(memory: &str, name: &str, source: &str, expected: &[String]) {
    let run = run_within_budget(
        &format!("{name}_{memory}"),
        source,
        &["--run", "--no-warnings", &format!("--memory={memory}")],
        &[
            ("OSPREY_ARC_DEBUG", "1"),
            ("OSPREY_OWNERSHIP_DEBUG", "1"),
            ("OSPREY_SCRIBBLE_FREES", "1"),
        ],
    );
    assert!(
        run.is_ok(),
        "{name}/{memory} did not start: {:?}",
        run.err()
    );
    let Ok(run) = run else { return };
    let printed: Vec<&str> = run.stdout.lines().collect();
    let wrong = expected
        .iter()
        .zip(&printed)
        .position(|(wanted, got)| wanted != got);
    if let Some(at) = wrong {
        assert_eq!(
            printed.get(at).copied(),
            expected.get(at).map(String::as_str),
            "{name}/{memory}, line {at}"
        );
    }
    assert_eq!(
        run.code,
        Some(0),
        "{name}/{memory}: {} {}",
        run.summary(),
        run.stderr
    );
    assert_eq!(
        printed.len(),
        expected.len(),
        "{name}/{memory}: {}",
        run.stderr
    );
    assert!(
        memory == "gc" || run.stderr.contains("exit: 0 live objects"),
        "{name}/{memory}: {}",
        run.stderr
    );
}
