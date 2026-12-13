//! [ERR-DEADLINE] [EFFECTS-FIBER-PERFORM] A timed worker that waits for a
//! handler turn another fiber holds misses its whole `try` when the budget runs
//! out, through an arithmetic helper, a total helper and a `finally`.
//!
//! The scenario needs two fibers running at once, so it is native only: wasm32
//! runs fibers one at a time in spawn order ([CONCURRENCY-WASM]), where no turn
//! is ever contested and the worker correctly finishes its `try`.

use super::repo_root;
use repo_root::repo_root;

use std::process::Command;

const FIXTURES: &str = "src/toolchain/crates/osprey-cli/tests/fixtures";

/// Run one twin under one memory backend, answering its exit code and stdout.
fn run(twin: &str, memory: &str) -> (Option<i32>, String) {
    let root = repo_root();
    let source = root.join(FIXTURES).join(twin);
    match Command::new(env!("CARGO_BIN_EXE_osprey"))
        .current_dir(&root)
        .arg(&source)
        .args(["--run", "--quiet", &format!("--memory={memory}")])
        .output()
    {
        Ok(out) => (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        ),
        Err(e) => (None, format!("spawn failed: {e}")),
    }
}

#[test]
fn a_contested_timed_turn_misses_the_whole_try_in_both_flavors_and_backends() {
    let golden_path = repo_root()
        .join(FIXTURES)
        .join("contended_turn_deadline.expectedoutput");
    let golden = std::fs::read_to_string(&golden_path).unwrap_or_default();
    assert!(
        golden.contains("1..3"),
        "missing golden {}",
        golden_path.display()
    );
    for twin in [
        "contended_turn_deadline.osp",
        "contended_turn_deadline.ospml",
    ] {
        for memory in ["gc", "arc", "ownership"] {
            let (code, stdout) = run(twin, memory);
            assert_eq!(code, Some(0), "{twin} --memory={memory} failed:\n{stdout}");
            assert_eq!(
                stdout, golden,
                "{twin} --memory={memory} drifted from its golden"
            );
            assert!(
                !stdout.contains("unexpected try result"),
                "{twin} --memory={memory}: the try completed"
            );
            assert_eq!(
                stdout.matches("expired turn cleanup").count(),
                1,
                "{twin} --memory={memory}: finally must run once"
            );
        }
    }
}
