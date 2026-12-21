# The provenance ledger `trusted.json` of [VERIFY-TCB-LEDGER] (spec 0058): what
# a verified package proved, and every assumption it did not. An `extern`
# entry is an assumption backed by fuzzing evidence, never a proof.
#
# `src/toolchain/schemas/trusted.td` is the only definition of these types. The package
# that writes the ledger (`@osprey/contracts`) and the audit that reads it
# (`osprey verify audit`, [VERIFY-TCB-AUDIT]) generate their codecs from it.
typeDiagram
@skipTargets(rust)
alias U64 = Int

# Which sanitizers a fuzzing campaign ran under.
#: derive Eq serde::Serialize serde::Deserialize
type Sanitizers {
    # `AddressSanitizer`.
    asan: Bool
    # `UndefinedBehaviorSanitizer`.
    ubsan: Bool
    # `ThreadSanitizer`.
    tsan: Bool
}

# The contract assumed of one `extern` symbol and the evidence for it
# ([VERIFY-FALSIFY-TRUSTED-FFI]).
#: derive serde::Serialize serde::Deserialize
type ExternContract {
    # The linked symbol.
    symbol: String
    # Each `@requires` clause, as written.
    requires: List<String>
    # Each `@ensures` clause, as written.
    ensures: List<String>
    # Fuzz inputs run against the contract.
    fuzz_runs: U64
    # Branch coverage those inputs reached, in percent.
    fuzz_branch_coverage_pct: Float
    # Inputs that broke the contract; a ledger with any fails the audit.
    fuzz_failures: U64
    # Sanitizers the runs were made under.
    sanitizers: Sanitizers
}

# One package's ledger.
#: derive serde::Serialize serde::Deserialize
type TrustedLedger {
    # Ledger format version.
    version: U64
    # The package the ledger describes.
    package: String
    # Digest of the proof kernel that checked every obligation.
    kernel_digest: String
    # Obligations the kernel accepted a proof term for.
    obligations_proved: U64
    # Obligations assumed in user code: always 0 ([VERIFY-NO-ESCAPE]).
    obligations_assumed_in_user_code: U64
    # Emitted functions whose IR `ir_lean` proved ([VERIFY-EMBEDDING-IR-CLOSURE]).
    ir_lean_verified_functions: U64
    # Every `extern` contract the package assumes.
    externs: List<ExternContract>
}
