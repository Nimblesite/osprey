//! Fixture repositories and binary runners shared by the proof coverage tests.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "fixture and report shape failures must fail the test immediately"
)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A fresh directory under the system temp dir holding `files`.
pub(crate) fn fixture(files: &[(&str, &str)]) -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("proof-coverage-{}-{n}", std::process::id()));
    let _gone = std::fs::remove_dir_all(&root);
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().expect("fixture file has a parent"))
            .expect("create fixture dir");
        std::fs::write(&file, text).expect("write fixture file");
    }
    root
}

/// Runs one of the crate's binaries in `dir`.
pub(crate) fn run(binary: &str, dir: &Path, args: &[&str]) -> Output {
    Command::new(binary)
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run binary")
}

/// The binary's stdout as JSON, asserting it exited 0.
pub(crate) fn json(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("stdout is JSON")
}

/// `(name, lines, proofs)` for every function of a report.
pub(crate) fn functions(report: &Value) -> Vec<(String, u64, Vec<String>)> {
    field(report, "functions")
        .as_array()
        .expect("functions")
        .iter()
        .map(|f| {
            let proofs = field(f, "proofs")
                .as_array()
                .expect("proofs")
                .iter()
                .map(|p| p.as_str().expect("gate").to_owned())
                .collect();
            (
                field(f, "name").as_str().expect("name").to_owned(),
                field(f, "lines").as_u64().expect("lines"),
                proofs,
            )
        })
        .collect()
}

/// The function called `name` in `report`.
pub(crate) fn function(report: &Value, name: &str) -> (u64, Vec<String>) {
    functions(report)
        .into_iter()
        .find(|(n, _, _)| n == name)
        .map_or_else(
            || panic!("no function {name} in {report}"),
            |(_, lines, proofs)| (lines, proofs),
        )
}

/// `value[key]`, or `null` when it is absent.
pub(crate) fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&Value::Null)
}

/// The `proof-coverage` binary.
pub(crate) const MEASURE: &str = env!("CARGO_BIN_EXE_proof-coverage");
/// The `proof-coverage-sum` binary.
pub(crate) const SUM: &str = env!("CARGO_BIN_EXE_proof-coverage-sum");

/// Every function a gate proved only for inputs somebody picked, with its gates.
pub(crate) fn picked(report: &Value) -> Vec<(String, Vec<String>)> {
    field(report, "functions")
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f.get("picked").is_some())
        .map(|f| {
            let gates = field(f, "picked").as_array().into_iter().flatten();
            (
                field(f, "name").as_str().unwrap_or_default().to_owned(),
                gates
                    .filter_map(|g| g.as_str().map(str::to_owned))
                    .collect(),
            )
        })
        .collect()
}
