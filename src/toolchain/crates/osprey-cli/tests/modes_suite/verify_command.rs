//! [VERIFY-TCB-LEDGER], [VERIFY-TCB-AUDIT]: `osprey verify audit <trusted.json>`
//! checks a package's provenance ledger through the real `osprey` binary,
//! accepting valid sanitizer-backed ledgers and rejecting tampered, un-fuzzed,
//! or assumption-bearing ledgers with plain-English diagnostics.

#![expect(
    clippy::expect_used,
    reason = "fixture setup failures must fail the test immediately"
)]

use std::path::PathBuf;
use std::process::{Command, Output};

use super::testkit;

const VALID_LEDGER: &str = r#"{
  "version": 1,
  "package": "@osprey/demo",
  "kernel_digest": "sha256:abc123",
  "obligations_proved": 42,
  "obligations_assumed_in_user_code": 0,
  "ir_lean_verified_functions": 12,
  "externs": [
    {
      "symbol": "osp_fft_step",
      "requires": ["n > 0"],
      "ensures": ["result >= 0"],
      "fuzz_runs": 100000,
      "fuzz_branch_coverage_pct": 98.5,
      "fuzz_failures": 0,
      "sanitizers": { "asan": true, "ubsan": true, "tsan": true }
    }
  ]
}"#;

const BROKEN_LEDGER: &str = r#"{
  "version": 2,
  "package": "",
  "kernel_digest": "   ",
  "obligations_proved": 5,
  "obligations_assumed_in_user_code": 3,
  "ir_lean_verified_functions": 1,
  "externs": [
    {
      "symbol": "",
      "requires": [],
      "ensures": [],
      "fuzz_runs": 0,
      "fuzz_branch_coverage_pct": 140.0,
      "fuzz_failures": 2,
      "sanitizers": { "asan": false, "ubsan": false, "tsan": false }
    }
  ]
}"#;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        Self(testkit::scratch_dir(&format!("verify_{name}")).expect("scratch directory"))
    }

    fn write(&self, file: &str, text: &str) -> PathBuf {
        let path = self.0.join(file);
        std::fs::write(&path, text).expect("write fixture");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

fn osprey(args: &[&str]) -> (Option<i32>, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .args(args)
        .output()
        .expect("run osprey");
    let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
    (status.code(), text(stdout), text(stderr))
}

#[test]
fn osprey_verify_audit_accepts_valid_ledger_and_rejects_violations() {
    let scratch = Scratch::new("audit");
    let valid = scratch.write("valid.json", VALID_LEDGER);
    let (code, out, err) = osprey(&["verify", "audit", &valid.to_string_lossy()]);
    assert_eq!((code, err.as_str()), (Some(0), ""), "stdout: {out}");
    assert_eq!(
        out,
        "audited '@osprey/demo' (kernel sha256:abc123): 42 obligations proved, 0 assumed, 12 IR-verified functions, 1 fuzzed extern(s) (1 with TSan)\n"
    );

    let broken = scratch.write("broken.json", BROKEN_LEDGER);
    let (code, out, err) = osprey(&["verify", "audit", &broken.to_string_lossy()]);
    assert_eq!((code, out.as_str()), (Some(1), ""), "stderr: {err}");
    testkit::shows(
        &err,
        &[
            "Ledger version is 2, expected 1.",
            "Ledger field 'package' is empty.",
            "Ledger field 'kernel_digest' is empty.",
            "assumes 3 obligation(s) in user code (must be 0).",
            "An extern entry has an empty 'symbol'.",
            "declares neither '@requires' nor '@ensures'.",
            "has 0 fuzz runs.",
            "recorded 2 fuzz failure(s).",
            "has invalid branch coverage '140%'.",
            "was not fuzzed under asan and ubsan.",
        ],
    );

    let malformed = scratch.write("malformed.json", "{not json");
    let (code, out, err) = osprey(&["verify", "audit", &malformed.to_string_lossy()]);
    assert_eq!((code, out.as_str()), (Some(1), ""), "stderr: {err}");
    assert!(err.contains("invalid trusted ledger JSON"), "{err}");

    let missing = scratch.0.join("missing.json");
    let (code, out, err) = osprey(&["verify", "audit", &missing.to_string_lossy()]);
    assert_eq!((code, out.as_str()), (Some(1), ""), "stderr: {err}");
    assert!(
        err.starts_with(&format!("{}: ", missing.display())),
        "{err}"
    );

    for args in [
        &["verify"][..],
        &["verify", "audit"],
        &["verify", "unknown", "x.json"],
        &["verify", "audit", "a.json", "b.json"],
    ] {
        assert_eq!(
            osprey(args),
            (
                Some(2),
                String::new(),
                String::from("usage: osprey verify audit <trusted.json>\n")
            )
        );
    }

    let (_, _, usage) = osprey(&["--no-such-flag"]);
    assert!(
        usage.contains("osprey verify audit <trusted.json>"),
        "{usage}"
    );
}
