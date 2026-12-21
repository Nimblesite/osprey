//! Round-trip and codec parity tests for `src/toolchain/schemas/trusted.td`
//! ([VERIFY-TCB-LEDGER]).

use osprey_project::trusted_model::{ExternContract, Sanitizers, TrustedLedger};

#[test]
fn trusted_ledger_round_trips_through_serde_json() {
    let ledger = TrustedLedger {
        version: 1,
        package: String::from("@osprey/demo"),
        kernel_digest: String::from("sha256:abc123"),
        obligations_proved: 42,
        obligations_assumed_in_user_code: 0,
        ir_lean_verified_functions: 12,
        externs: vec![ExternContract {
            symbol: String::from("osp_fft_step"),
            requires: vec![String::from("n > 0")],
            ensures: vec![String::from("result >= 0")],
            fuzz_runs: 100_000,
            fuzz_branch_coverage_pct: 98.5,
            fuzz_failures: 0,
            sanitizers: Sanitizers {
                asan: true,
                ubsan: true,
                tsan: false,
            },
        }],
    };
    let cloned = ledger.clone();
    assert_eq!(ledger, cloned);
    assert_eq!(
        ledger.externs.first().map(|entry| &entry.sanitizers),
        cloned.externs.first().map(|entry| &entry.sanitizers)
    );
    assert!(format!("{ledger:?}").contains("@osprey/demo"));
    let json = serde_json::to_string(&ledger).expect("serialize TrustedLedger");
    let decoded: TrustedLedger = serde_json::from_str(&json).expect("deserialize TrustedLedger");
    assert_eq!(decoded, ledger);
}
