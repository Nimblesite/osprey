//! [PROOF-COVERAGE-GATES] The measure over this repository: every function a
//! CI proof gate extracts from the C runtime is found and counted as proved,
//! and no Rust crate claims a proof.

use super::common::{field, functions, json, run, MEASURE};
use std::path::PathBuf;

fn repo() -> PathBuf {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    here.ancestors()
        .find(|dir| dir.join("scripts/make/proof.mk").is_file())
        .map(PathBuf::from)
        .unwrap_or(here)
}

/// Every `--func=<name>` in the gate scripts `scripts/make/proof.mk` runs.
fn extracted() -> Vec<String> {
    let root = repo();
    let makefile = std::fs::read_to_string(root.join("scripts/make/proof.mk")).unwrap_or_default();
    let mut names: Vec<String> = makefile
        .split("bash scripts/proof/")
        .skip(1)
        .filter_map(|rest| rest.split_once(".sh").map(|(stem, _)| stem.to_owned()))
        .flat_map(|stem| {
            let script = std::fs::read_to_string(root.join(format!("scripts/proof/{stem}.sh")))
                .unwrap_or_default();
            script
                .split("--func=")
                .skip(1)
                .filter_map(|r| r.split_whitespace().next().map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

#[test]
fn every_function_a_runtime_gate_extracts_is_counted_as_proved() {
    let root = repo();
    let report = json(&run(
        MEASURE,
        &root,
        &["c", "src/toolchain/compiler/runtime"],
    ));
    let wanted = extracted();
    assert!(
        wanted.len() >= 9,
        "the runtime gates extract at least nine distinct functions: {wanted:?}"
    );
    let all = functions(&report);
    for name in &wanted {
        let proved = all
            .iter()
            .any(|(n, _, proofs)| n == name && !proofs.is_empty());
        assert!(
            proved,
            "{name} is extracted by a CI gate but not counted as proved"
        );
    }
    let proved: Vec<&String> = all
        .iter()
        .filter(|(_, _, p)| !p.is_empty())
        .map(|(n, _, _)| n)
        .collect();
    assert!(
        proved.iter().all(|n| wanted.contains(n)),
        "only extracted functions are proved: {proved:?}"
    );
    let total = field(&report, "total_lines").as_u64().unwrap_or(0);
    let verified = field(&report, "verified_lines").as_u64().unwrap_or(0);
    assert!(
        total > 10_000 && verified > 0 && verified < total,
        "{verified}/{total}"
    );
    assert!(
        all.iter().any(|(n, _, _)| n == "osprey_list_append_take"),
        "the C scanner finds the list runtime"
    );
    let files: Vec<&str> = field(&report, "functions")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| field(f, "file").as_str())
        .collect();
    assert!(
        files
            .iter()
            .all(|f| !f.rsplit('/').next().unwrap_or_default().contains("test")),
        "test sources are not product code"
    );
}

#[test]
fn no_rust_crate_is_proved_and_this_crate_counts_its_own_code() {
    let root = repo();
    let report = json(&run(
        MEASURE,
        &root,
        &[
            "rust",
            "src/toolchain/benchmarks/proof/osprey-proof-coverage",
        ],
    ));
    assert_eq!(field(&report, "unit"), "osprey-proof-coverage");
    assert_eq!(field(&report, "verified_lines"), 0);
    let names: Vec<String> = functions(&report).into_iter().map(|f| f.0).collect();
    for name in [
        "cli::measure",
        "cli::total",
        "main",
        "report::Report::new",
        "c_source::definitions",
        "gates::theorems",
    ] {
        assert!(names.iter().any(|n| n == name), "{name} in {names:?}");
    }
}
