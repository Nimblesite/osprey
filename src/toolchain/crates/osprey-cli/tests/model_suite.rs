//! Programs run for real and compared with a model written here, which works
//! the answers out without the compiler. Each file is one promise of the code
//! generator, tried on every edge value or on many random programs.
#![cfg(unix)]

#[path = "model_suite/arithmetic.rs"]
mod arithmetic;
#[path = "common/bounded.rs"]
mod bounded;
#[path = "common/bounded_program.rs"]
mod bounded_program;
#[path = "model_suite/dice.rs"]
mod dice;
#[path = "model_suite/first_fault.rs"]
mod first_fault;
#[path = "model_suite/integers.rs"]
mod integers;
#[path = "model_suite/lists.rs"]
mod lists;
#[path = "model_suite/scope.rs"]
mod scope;
#[path = "model_suite/work.rs"]
mod work;

use bounded_program::run_within_budget;

/// Runs `source` under both memory managers and compares every line it prints
/// with `expected`. Under ARC a freed value is overwritten at once, and
/// nothing may be alive at the end.
fn assert_prints(name: &str, source: &str, expected: &[String]) {
    for memory in ["gc", "arc"] {
        let run = run_within_budget(
            &format!("{name}_{memory}"),
            source,
            &["--run", "--no-warnings", &format!("--memory={memory}")],
            &[("OSPREY_ARC_DEBUG", "1"), ("OSPREY_SCRIBBLE_FREES", "1")],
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
}
