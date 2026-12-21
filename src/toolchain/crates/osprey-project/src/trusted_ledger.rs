//! Provenance ledger audit of [VERIFY-TCB-LEDGER] and [VERIFY-TCB-AUDIT]
//! (`docs/specs/language/0058-ContractsAndVerifiedCode.md`).
//!
//! Checks that a package's `trusted.json` carries a valid schema version,
//! package name, proof-kernel digest, zero assumed obligations in user code
//! ([VERIFY-NO-ESCAPE]), and passing sanitizer-backed fuzz evidence for every
//! declared `extern` contract ([VERIFY-FALSIFY-TRUSTED-FFI]).

use crate::trusted_model::{ExternContract, Sanitizers, TrustedLedger};

/// Supported schema version of `trusted.json`.
const LEDGER_VERSION: u64 = 1;

/// Parse `text` as a [`TrustedLedger`] and audit every TCB invariant.
///
/// # Errors
/// Returns every schema or policy violation found in the ledger.
pub fn audit_json(text: &str) -> Result<TrustedLedger, Vec<String>> {
    let ledger: TrustedLedger = serde_json::from_str(text)
        .map_err(|error| vec![format!("invalid trusted ledger JSON: {error}")])?;
    audit(&ledger)?;
    Ok(ledger)
}

/// Audit a decoded [`TrustedLedger`] against [VERIFY-TCB-AUDIT].
///
/// # Errors
/// Returns every violation that prevents the ledger from passing the gate.
pub fn audit(ledger: &TrustedLedger) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    audit_header(ledger, &mut errors);
    for contract in &ledger.externs {
        audit_extern(contract, &mut errors);
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Format a one-line human-readable summary of an audited [`TrustedLedger`].
#[must_use]
pub fn summary(ledger: &TrustedLedger) -> String {
    let tsan_count = ledger
        .externs
        .iter()
        .filter(|entry| entry.sanitizers.tsan)
        .count();
    format!(
        "audited '{}' (kernel {}): {} obligations proved, {} assumed, {} IR-verified functions, {} fuzzed extern(s) ({} with TSan)",
        ledger.package,
        ledger.kernel_digest,
        ledger.obligations_proved,
        ledger.obligations_assumed_in_user_code,
        ledger.ir_lean_verified_functions,
        ledger.externs.len(),
        tsan_count,
    )
}

fn audit_header(ledger: &TrustedLedger, errors: &mut Vec<String>) {
    if ledger.version != LEDGER_VERSION {
        errors.push(format!(
            "Ledger version is {}, expected {LEDGER_VERSION}. Regenerate trusted.json with the current compiler.",
            ledger.version
        ));
    }
    if ledger.package.trim().is_empty() {
        errors.push(String::from(
            "Ledger field 'package' is empty. Record the verified package name.",
        ));
    }
    if ledger.kernel_digest.trim().is_empty() {
        errors.push(String::from(
            "Ledger field 'kernel_digest' is empty. Record the digest of the kernel that checked the obligations.",
        ));
    }
    if ledger.obligations_assumed_in_user_code != 0 {
        errors.push(format!(
            "Package '{}' assumes {} obligation(s) in user code (must be 0). Prove every user obligation through the kernel.",
            ledger.package, ledger.obligations_assumed_in_user_code
        ));
    }
}

fn audit_extern(contract: &ExternContract, errors: &mut Vec<String>) {
    let symbol = contract.symbol.trim();
    if symbol.is_empty() {
        errors.push(String::from(
            "An extern entry has an empty 'symbol'. Name the linked foreign symbol.",
        ));
    }
    if contract.requires.is_empty() && contract.ensures.is_empty() {
        errors.push(format!(
            "Extern symbol '{symbol}' declares neither '@requires' nor '@ensures'. State the foreign contract explicitly."
        ));
    }
    audit_fuzz_evidence(symbol, contract, errors);
    audit_sanitizers(symbol, &contract.sanitizers, errors);
}

fn audit_fuzz_evidence(symbol: &str, contract: &ExternContract, errors: &mut Vec<String>) {
    if contract.fuzz_runs == 0 {
        errors.push(format!(
            "Extern symbol '{symbol}' has 0 fuzz runs. Fuzz every extern contract before auditing."
        ));
    }
    if contract.fuzz_failures > 0 {
        errors.push(format!(
            "Extern symbol '{symbol}' recorded {} fuzz failure(s). Fix the contract or foreign code and re-fuzz.",
            contract.fuzz_failures
        ));
    }
    let coverage = contract.fuzz_branch_coverage_pct;
    if !coverage.is_finite() || !(0.0..=100.0).contains(&coverage) {
        errors.push(format!(
            "Extern symbol '{symbol}' has invalid branch coverage '{coverage}%'. Record a finite percentage in 0..=100."
        ));
    }
}

fn audit_sanitizers(symbol: &str, sanitizers: &Sanitizers, errors: &mut Vec<String>) {
    let mut missing = Vec::new();
    if !sanitizers.asan {
        missing.push("asan");
    }
    if !sanitizers.ubsan {
        missing.push("ubsan");
    }
    if !missing.is_empty() {
        errors.push(format!(
            "Extern symbol '{symbol}' was not fuzzed under {}. Re-run the FFI fuzz harness with ASan and UBSan enabled.",
            missing.join(" and ")
        ));
    }
}
