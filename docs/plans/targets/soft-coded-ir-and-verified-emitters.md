# Delivery Plan: Soft-Coded Output IR and Verified Multi-Target Comptime Emission [SOFT-IR-PLAN]

**Status: not started (parked).** Stabilization mode bans new features; no implementation step below begins until the user lifts stabilization for this plan and its upstream prerequisites (`[TARGET-PLAN]` and Stages A–B of [compile-time metaprogramming](../language/compile-time-metaprogramming.md)) are in place.

**Normative specifications:** [Soft-Coded Output IR (`[SOFT-IR]`)](../../specs/compiler/SoftCodedIR.md) · [Targets (`[TARGET]`)](../../specs/compiler/Targets.md) · [Compile-time Metaprogramming (`[META]`)](../../specs/language/0056-Metaprogramming.md) · [Expansion Engine (`[EXPAND]`)](../../specs/compiler/ExpansionEngine.md) · [IR to Lean (`[IR-LEAN]`)](../../specs/tooling/IrToLean.md) · [Proof Coverage (`[PROOF-COVERAGE]`)](../../specs/tooling/ProofCoverage.md) · [Contracts and Verified Code (`[VERIFY]`)](../../specs/language/0058-ContractsAndVerifiedCode.md) · [Macro Tooling (`[LSP-MACRO]`)](../../specs/tooling/MacroTooling.md).

## Goal

Turn Osprey's compiler into one unified, multi-stage, proof-carrying comptime macro machine across heterogeneous targets (LLVM, direct WebAssembly, MLIR/GPU dialects, JS, Python, Dart, UB-free C, native ISAs, and user-defined domain targets) — supporting both **compiler-level full target definitions** (`total static handler Emit<T>`) and **scoped lowering hooks with full type, layout, effect, ownership, and kernel-proved fact context** (`partial static handler Emit<T>` + `LowerReflect`) — gated unconditionally by **mandatory formal verification of the actual emitted output** in Osprey's `<5,000`-LOC proof kernel (`EmissionCertificate`).

Every phase closes **only** when all acceptance gates pass in CI across GC, Perceus ARC, Compile-Time Ownership (where accepted), and WebAssembly (`wasm32`/`wasm32-direct`), with zero compiler panics (`[FAILURE-EXPLICIT]`), zero duplicated runners (`[EXPAND-SHARED]`, `deslop` headroom green), closed-front tests green (`[TARGET-ADD-CLOSED]`), single-instruction mutation twins 100% rejected, and `EMITTED IR PROVED` strictly ratcheted upward (`[PROOF-COVERAGE-RATCHET]`).

---

## Phase Dependency Graph

```mermaid
flowchart LR
    TP["Targets Plan [TARGET-PLAN]"] --> S0["Phase S0: CoreIR Schema (core_ir.td) + Sem_CoreIR"]
    M1["Proof Plan M1 + IR-LEAN Audits"] --> S1["Phase S1: @osprey/target-semantics + Multi-Target IrToLean"]
    S0 --> S1
    MetaB["Metaprogramming Stages A-B"] --> S2["Phase S2: Level-1c Emit<T> + LowerReflect + Soft-Coded Targets"]
    S0 --> S2
    S2 --> S3["Phase S3: Scoped Lowering Hooks + Typed Quasiquotes + VerifiedFacts"]
    C4["Contracts Plan Phases 4-5 + Phase D"] --> S3
    S1 --> S4["Phase S4: Mandatory Output Verification Gate (V1/V2/V3) + EmissionCertificate"]
    S3 --> S4
    S4 --> S5["Phase S5: Multi-Target Expansion (MLIR/GPU, JS/Py/Dart, C, Native ISAs)"]
    S4 --> S6["Phase S6: Composable Nanopass Dialects + Verified Optimization Hooks"]
    S5 --> S7["Phase S7: CLI/LSP Tooling, Cert Replay, Attack Suite & Mutation Gates"]
    S6 --> S7
```

---

## Decisions (Spike Before Building)

Each architectural choice is settled by a short, measured spike recorded here with numbers before its dependent phase starts.

- [ ] **D1 — `CoreIR` region encoding:** Flat indexed region arenas vs nested algebraic trees in `core_ir.td`. Spike: measure serialization size (`tdbin` and JSON), Rust/Osprey decode time, and Lean kernel reduction cost on `single_owner.test.osp` and `gpt2`. Pick the representation with lower Lean kernel forcing cost (`[IR-LEAN-FORCE]`).
- [ ] **D2 — Tier V2 SMT proof producer:** `cvc5` Alethe + `lean-smt` vs Z3 + Carcara vs pure-Osprey LRAT `bv_decide` first. Spike: run 50 arithmetic/bitwise/ownership lowering hooks through all three and record reconstruction success rate, wall time, and Osprey kernel replay time.
- [ ] **D3 — Direct Wasm lifter host:** Pure Osprey binary decoder (`@osprey/wasm-reader`) vs thin `wasmparser` front-end emitting `typeDiagram` AST. Pick pure Osprey (`[IR-LEAN-READER-PURE]`) unless binary size or parse latency exceeds budget (`<= 2 ms` per 100-function module).
- [ ] **D4 — Target quasiquote grammar boundary:** Reuse tree-sitter target grammars (`tree-sitter-llvm`, `tree-sitter-wat`, `tree-sitter-wgsl`) inside `[META-SYNTAX-LITERAL]` vs pure-Osprey recursive-descent parsers generated per target package. Spike: measure browser-compiler Wasm binary size impact.

---

## Phase S0 — Canonical `CoreIR` Schema (`core_ir.td`) and `Sem_CoreIR`

**Implements:** `[SOFT-IR-CORE-SCHEMA]`, `[SOFT-IR-CORE-STRUCTURED]`, `[SOFT-IR-CORE-SEMANTICS]`, `[SOFT-IR-INV-ONE-CORE]`
**Depends on:** `[TARGET-PLAN]` (`compile-targets-and-code-generation.md`)

- [ ] **S0.1 Author `src/toolchain/schemas/core_ir.td` and `src/toolchain/schemas/emission_cert.td`:** Declare the versioned `CoreProgram`, `CoreUnit`, `CoreRegion`, `CoreOp`, `CoreType`, `AbiLayout`, `EffectRow`, `OwnershipNote`, `VerifiedFact`, `OriginRef`, `UnitReceipt`, and `EmissionCertificate` schemas. Extend `make models` to generate Rust (`osprey-core-ir`), Osprey (`@osprey/core-ir`), `tdbin`/JSON codecs, and Lean inductive definitions (`CoreIr/Syntax.lean`). Check: `_check_programs` fails on any schema drift.
- [ ] **S0.2 Lowering pass & structural verifier:** Lower typed canonical AST to `CoreIR` with structured control flow, explicit closure conversion, ADT layouts, effect tables, tail-call flags, ownership/Perceus annotations, and `OriginRef` chains. Add a total structural verifier checking SSA dominance, region typing, and single-entry/single-exit unit boundaries before any emitter runs.
- [ ] **S0.3 Formal operational semantics `Sem_CoreIR` in Lean 4:** Formalize executable + relational `CoreIr/Semantics.lean` covering exact `Int64`/sized arithmetic + `ArithFault` (`0037`), IEEE-754 binary64, UTF-8/NUL strings, algebraic effects (`0017`), and `OwnershipLedger` transitions (`0018`). Check: kernel replays cleanly under GC, ARC, and Wasm32.
- [ ] **S0.4 Differential test `Sem_CoreIR` against native and Wasm goldens:** Run `Sem_CoreIR` over the portable `src/osprey/tests/` corpus and assert byte-identical outputs against native and `wasm32` goldens (`0` divergences).

### Acceptance Gate S0
- Existing LLVM emission routed through `CoreIR` produces **byte-identical** IR across the entire corpus (`[SOFT-IR-INV-NO-HARM]`).
- `Sem_CoreIR` checks in Osprey's proof kernel and matches native goldens on 100% of pure/arithmetic/collection/ownership corpus fixtures.

---

## Phase S1 — `@osprey/target-semantics` Scaffold and Multi-Target `[IR-LEAN]` Generalization

**Implements:** `[SOFT-IR-SEMANTICS-PKG]`, `[SOFT-IR-SEM-SCAFFOLD]`, `[IR-LEAN-MULTITARGET]`
**Depends on:** Phase S0, Proof Plan M1, and closing `[IR-LEAN-AUDIT-*]` items in [the proof plan](../proofs/proof-kernel-lean-bridge-and-mathlib.md#proofs-about-the-compilers-output-ir-lean).

- [ ] **S1.1 Close all open `[IR-LEAN-AUDIT-*]` soundness findings first:** Complete `[IR-LEAN-AUDIT-LEDGER]` (borrow/move/endBorrow ledger rules + totality), `[IR-LEAN-AUDIT-POISON]` (explicit poison modeling or refusal of `nsw`/`nuw`/oversized shifts), `[IR-LEAN-AUDIT-BITWISE]` (two's-complement width & `i1` normalization), and `[IR-LEAN-AUDIT-COMPOSE]` (tie `callExt` ARC/ownership models to compiled runtime proofs).
- [ ] **S1.2 Extract `@osprey/target-semantics` reusable Lean/kernel library:** Factor parametric block-and-offset memory (32/64-bit), `OwnershipLedger`, exact sized numerics + `ArithOutcome` + `Poisoned<V>`, DimSum module/event/wrapper combinators, CompCertO simulation conventions `Conv_T`, Lean-MLIR generic SSA-with-regions semantics, and cut-bisimulation tactics out of `LlvmSubset`.
- [ ] **S1.3 Package `@osprey/semantics-llvm`:** Re-express `LlvmSubset` + `mlir-translate`/`@osprey/xdsl` lifter (`lift_llvm`) + `Conv_Llvm` on top of `@osprey/target-semantics` with zero lost proofs (`ir_proved` 100% preserved).
- [ ] **S1.4 Package `@osprey/semantics-wasm`:** Build pure-Osprey/verified binary lifter `lift_wasm`, WasmCert-inspired `WasmSemantics` (structured `block`/`loop`/`if`, `return_call`, 32-bit linear memory, runtime C-ABI calls), and `Conv_Wasm` over `@osprey/target-semantics`. Prove the first WebAssembly emitted-IR gates and record the `wasm` floor (`[PROOF-COVERAGE-EMITTER-FLOOR]`, `[PROOF-COVERAGE-EMITTER-ENTRY]`).

### Acceptance Gate S1
- Both `@osprey/semantics-llvm` and `@osprey/semantics-wasm` check in Osprey's proof kernel across GC, ARC, and Wasm32.
- Every open `[IR-LEAN-AUDIT-*]` counterexample is rejected by Lean's kernel and Osprey's kernel.
- `EMITTED IR PROVED` ratchets strictly upward across both `ir` (LLVM) and `wasm` scopes.

---

## Phase S2 — Level-1c `Emit<T>`, `LowerReflect`, and Compiler-Level Soft-Coded Targets

**Implements:** `[SOFT-IR-UNIFIED]`, `[SOFT-IR-ALGEBRA]`, `[SOFT-IR-COMPILER]`, `[SOFT-IR-ENGINE-REUSE]`, `[SOFT-IR-INV-ZERO-PRIVILEGE]`
**Depends on:** Phase S0, Metaprogramming Stages A–B

- [ ] **S2.1 Add `Emit<T>` and `LowerReflect` to `[META-EFFECTS-EXPANDER]`:** Expose the total tagless-final algebra `CoreIrAlgebra<T>` and cache-tracked `LowerReflect` queries in the shared `[EXPAND]` evaluator and worker protocol (`EmitRequest` / `EmitResponse` over `tdbin`/JSON). Verify totality check rejects any compiler-level emitter missing a `CoreOpKind` arm (`[SOFT-IR-COMPILER-TOTAL]`).
- [ ] **S2.2 Migrate shipped LLVM and Direct-Wasm emitters behind `Emit<T>`:** Express `@osprey/target-llvm` and `@osprey/target-wasm` as first-class implementations of the exact same seam user packages use (`[SOFT-IR-INV-ZERO-PRIVILEGE]`). Check: byte-identical output across the entire corpus (`[SOFT-IR-INV-NO-HARM]`).
- [ ] **S2.3 First user-space soft-coded target package (zero Rust changes):** Author `@osprey/target-c` (portable UB-free Clight-subset emitter) 100% in level-1 Osprey using `Emit<ClightIr>` + `LowerReflect` and wire it solely through `[target.c-portable]` in `osprey.toml`. Check: `[TARGET-ADD-CLOSED]` CI guard confirms zero edits to `osprey-syntax`, `osprey-ast`, `osprey-types`, or `osprey-codegen`; portable corpus matches native goldens byte-for-byte.
- [ ] **S2.4 Content-addressed emission caching & early cutoff (`[SOFT-IR-CACHE]`):** Record every `LowerReflect` query in `[EXPAND-CACHE]`; verify that untouched units re-emit in `<= 20 µs` and unchanged `TargetAst_T` outputs trigger early cutoff.

### Acceptance Gate S2
- Three heterogeneous targets (`@osprey/target-llvm`, `@osprey/target-wasm`, `@osprey/target-c`) compile the portable corpus through the unified `Emit<T>` seam with byte-exact golden parity and deterministic double-run verification across two hosts.

---

## Phase S3 — Scoped Lowering Hooks, Typed Quasiquotes, and `VerifiedFacts` Plumbing

**Implements:** `[SOFT-IR-HOOK]`, `[SOFT-IR-HOOK-ORDER]`, `[SOFT-IR-TYPED-OUTPUT]`, `[SOFT-IR-CORE-FACTS-SOUND]`
**Depends on:** Phase S2, Contracts Plan Phases 4–5 & Phase D (for kernel-checked `VerifiedFacts`)

- [ ] **S3.1 Surface syntax for verified lowering hooks (all flavors):** Fix per-flavor syntax for unit hooks, expression/block hooks, and pattern/type-directed hooks (`static hook ... for <target>` / `@lower(...)`) alongside `unsafe` raw hooks in Default, ML, Python, TypeScript, and Dart grammars (`[META-KERNEL-PARSE]`). Add grammar tests and `failscompilation/` malformed-hook tests for all five flavors.
- [ ] **S3.2 Scoped partial `Emit<T>` handler dispatch & precedence:** Implement innermost-scope dispatch, explicit `[target.<name>].hooks` ordering, `delegate()` forwarding to outer handlers, and hard compile errors on ambiguous overlapping pattern hooks (`[SOFT-IR-HOOK-ORDER]`).
- [ ] **S3.3 Typed Target IR builders & hygienic target quasiquotes (`[SOFT-IR-TYPED-OUTPUT]`):** Ship typed builders + hygienic delimited literals (`llvm{...}`, `wat{...}`, `mlir{...}`, `c{...}`) with target-level scope-set register/label hygiene and boundary checking. Test: colliding register/label names (`%0`, `%tmp`, `$x`, `bb0`) across nested hooks never capture.
- [ ] **S3.4 `VerifiedFacts` kernel-receipt plumbing:** Wire kernel-checked receipts from `@osprey/bounded`, `@osprey/contracts`, and `@osprey/datalog` into `CoreIR.facts` with receipt digests verified at Level 1b. Reject any attempt to inject an unreceipted fact into `LowerContext`.

### Acceptance Gate S3
- All four hook granularities (expression, function, lexical region, project-wide type/op pattern) work identically across Default, ML, Python, TypeScript, and Dart flavors.
- Ambiguous hooks, hygiene collisions, malformed target quasiquotes, and unreceipted fact injection all fail cleanly with AGENTS.md-compliant diagnostics.

---

## Phase S4 — Mandatory Output Verification Gate (Tiers V1, V2, V3) and `EmissionCertificate`

**Implements:** `[SOFT-IR-GATE-MANDATORY]`, `[SOFT-IR-COMPOSE]`, `[SOFT-IR-LADDER]`, `[SOFT-IR-CERT]`, `[SOFT-IR-TIER-V1]`, `[SOFT-IR-TIER-V2]`, `[SOFT-IR-TIER-V3]`, `[SOFT-IR-TIER-V4]`
**Depends on:** Phase S1, Phase S3

- [ ] **S4.1 Fast pre-proof differential falsifier (`<= 50 ms`):** Wire `@osprey/prop` to run `Sem_CoreIR(u_core)` vs `Sem_T(lift_T(bytes))` with boundary-value flooding (`INT64_MIN/MAX`, `±0.0`, `NaN`, `±Inf`, empty/singleton collections) and `OwnershipLedger` assertions before proof search. Check: broken hooks report minimal shrunk counterexamples in `< 50 ms`.
- [ ] **S4.2 Tier V1 universal rule instantiation:** Support universal soundness theorems attached to emitters, nanopasses, and Lean-MLIR-style rewrite rules; check side-conditions and replay compact instantiation terms in Osprey's `<5,000`-LOC kernel.
- [ ] **S4.3 Tier V2 certifying translation validation:** Implement `Keq`-style cut-bisimulation VCG from `CoreIR` regions + hook `ProofHints`, backed by: (a) kernel evaluation / LIA, (b) `O(n log n)` proof-producing e-graph congruence closure, (c) LRAT bitvector (`bv_decide`), and (d) Alive2-style SMT refinement via `cvc5`/Z3 reconstructing Alethe/Carcara certificates into Osprey kernel terms. Enforce strict rejection of unreconstructed `unsat`.
- [ ] **S4.4 Tier V3 explicit `@proof` certificate verification:** Synthesize exact Lean goal `Refines_T(u_core, lift_T(bytes), facts)` from live `CoreIR` + actual lifted bytes; check structural statement equality via `DeclarationBodies` (`[PROOF-KERNEL-THEORY]`) and axiom policy; replay in Osprey's kernel.
- [ ] **S4.5 Strict gate enforcement & `EmissionCertificate` emission:** Make `--verify-output=strict` the unconditional default for all verified targets and safe-mode hooks. Guarantee zero artifact written on any failure (`[COMPILER-RED-FAILS]`). Emit `EmissionCertificate`, wire into `trusted.json` (`TrustedLedger`) and `proof-coverage` (`[PROOF-COVERAGE-EMITTER]`), and implement independent replay via `osprey verify-cert <artifact> <cert.json>`.
- [ ] **S4.6 Quarantine Tier V4 (`--unsafe` / `--allow-unverified-target`):** Enforce CLI-only opt-in, hard error with `--sandbox` / `--verify-output=strict` / browser / CI release gates, loud build warning, `trusted.json` stamping, and `0%` `ProofCoverage` credit.

### Acceptance Gate S4
- Safe-mode lowering hooks (e.g., `verifiedUncheckedAdd`, `popcount64`, verified bounds-check elision) pass in safe builds AND under `--sandbox`, produce valid `EmissionCertificate`s replayed independently by `osprey verify-cert` across GC/ARC/Wasm32, and raise `EMITTED IR PROVED`.
- 100% of single-instruction mutants (dropped overflow check, stale phi, double-free, leak, off-by-one offset, wrong `nsw`, unrecognized opcode, forged certificate, wrong theorem statement, forbidden axiom) are rejected with zero output written.

---

## Phase S5 — Heterogeneous Multi-Target Expansion (MLIR/GPU, JS/Python/Dart, Native ISAs)

**Implements:** `[SOFT-IR-MULTITARGET]`, `[SOFT-IR-TARGET-FAMILIES]`, `[SOFT-IR-POLYTARGET]`
**Depends on:** Phase S4

- [ ] **S5.1 MLIR & GPU targets (`@osprey/target-mlir`, `@osprey/target-spirv`, `@osprey/target-wgsl`, `@osprey/target-metal`):** Soft-code GPU kernel emission at `[GPU-KERNEL-EXTRACT]` through `Emit<Mlir>` / `Emit<Spirv>` / `Emit<Wgsl>` / `Emit<Msl>` backed by Lean-MLIR SSA-with-regions semantics (`@osprey/semantics-mlir`) and DimSum host↔device boundary wrappers proving bit-exactness (`[GPU-FOLD]`, `[GPU-MATMUL]`, `[ARITH-DEVICE-RECOVERY]`).
- [ ] **S5.2 Managed runtime targets (`@osprey/target-js`, `@osprey/target-python`, `@osprey/target-dart`):** Implement soft-coded emitters + exact `Int64`/effect state-machine lowering + typed core semantics (`@osprey/semantics-js`, `@osprey/semantics-py`) verified against `Sem_CoreIR` and passing portable goldens.
- [ ] **S5.3 Direct native ISA prototype (`@osprey/target-riscv` or `@osprey/target-arm64`):** Demonstrate direct soft-coded machine-code lowering verified via `Keq` cut-bisimulation against a Lean ISA subset model.
- [ ] **S5.4 Poly-target single-build fixture:** Compile one multi-target Osprey application (host LLVM ARM64 + GPU Metal/SPIR-V compute kernel + `wasm32-direct` web module) with verified DimSum cross-target boundary wrappers in one build.

### Acceptance Gate S5
- At least five distinct target families (LLVM, Direct Wasm, MLIR/GPU, UB-free C, and JS/Python) pass portable goldens and strict `EmissionCertificate` verification under one unified `CoreIR` + `Emit<T>` + `<5,000`-LOC kernel.

---

## Phase S6 — Composable Nanopass Dialects and Verified Optimization Hooks

**Implements:** `[SOFT-IR-NANOPASS]`, `[SOFT-IR-NANOPASS-COMPOSE]`
**Depends on:** Phase S4

- [ ] **S6.1 Stacked nanopass handler composition & vertical proof chaining:** Implement vertical composition of `EmissionCertificate`s across multi-pass stacks `CoreIR → D_1 → ... → TargetIR` using CompCertO/DimSum refinement transitivity proved in Osprey's kernel.
- [ ] **S6.2 Production verified lowering hooks replacing hardcoded passes:**
  - Verified list bounds-check elision hook (`#826`, `#827`) driven by `VerifiedFact::BoundsElided` — works identically on LLVM and Direct Wasm!
  - Verified `Arith` overflow-check elision hook (`#831`) driven by `VerifiedFact::ArithDischarged` — works identically on LLVM, Wasm, and GPU targets!
  - Verified Perceus in-place reuse & loop-record-split hooks (`[OPT-LOOP-RECORD-SPLIT]`) driven by `OwnershipNote::reuseToken`.
  - Verified real-time audio / DSP SIMD lowering hooks (zero allocation, `nonblocking` verified via `VerifiedFact::PureNonBlocking`) for Perception workloads.

### Acceptance Gate S6
- Replacing hardcoded compiler optimizations with verified soft-coded hooks matches or beats baseline benchmarks (`src/toolchain/benchmarks/`) while raising `EMITTED IR PROVED` and deleting duplicated backend-specific code (`deslop` clean).

---

## Phase S7 — Tooling, LSP, Security Attack Suite, and Adversarial Mutation Gates

**Implements:** `[SOFT-IR-TOOLING]`, `[SOFT-IR-CLI]`, `[SOFT-IR-LSP]`, `[SOFT-IR-DIAG-BLAME]`, `[SOFT-IR-SECURITY]`, `[SOFT-IR-VERIFICATION]`
**Depends on:** Phases S5–S6

- [ ] **S7.1 CLI commands:** Ship `osprey expand --ir --target=<T> [--unit=<fn>] [--json]`, `osprey verify-ir --target=<T> [--strict]`, and `osprey verify-cert <artifact> <cert.json>`; add commented entries to `Makefile` (`make help`).
- [ ] **S7.2 Language server & editor UX (`osprey-lsp`):** Add verification CodeLens badges (`V1`/`V2`/`V3`/failed witness), side-by-side read-only `CoreIR ↔ Target IR` diff view, nanopass stepper, click-through origin highlighting (`OriginRef`), and async non-blocking Tier V2 checking meeting `[EXPAND-BUDGETS]`.
- [ ] **S7.3 Debug, coverage, and profiler attribution (`[SOFT-IR-DEBUG]`):** Wire `OriginMap` from soft-coded emitters and hooks into DWARF/Wasm name sections, stack traces, profiler grouping, and coverage attribution.
- [ ] **S7.4 Comprehensive security attack suite & adversarial mutation CI gate (`[SOFT-IR-VERIFICATION]`):**
  - Attack suite: undeclared FS/network/clock/env read, infinite loop / memory bomb in emitter or hook, register/label hygiene escape, unallowlisted dependency hook, `--unsafe --sandbox`, `--unsafe --verify-output=strict`, forged `EmissionCertificate`, mismatched theorem body, smuggled unrecognized opcode, unreceipted `VerifiedFact`.
  - Mutation suite: single-instruction mutants across every verified target family (LLVM, Wasm, MLIR/GPU, C, JS), asserting 100% rejection with zero emitted output.

### Acceptance Gate S7
- All CLI, LSP, debugger, security, determinism double-run, and mutation gates pass in CI phase 2 across Linux, macOS, and Windows within CI budgets (`<= 15 min` per suite, `<= 20 min` total `[CI-PHASES]`).

---

## Proof Obligations `[SOFT-IR-PROOF-OBLIGATIONS]`

Stated and checked in Osprey's `<5,000`-LOC proof kernel (`[PROOF-KERNEL]`), with executable definitions derived directly from shipped sources (`[MATH-CODE]`):

- [ ] **PO.1 DimSum horizontal hook compositionality (`[SOFT-IR-COMPOSE]`):** Replacing any unit `u_h` with a hooked target unit `u_h_hook` satisfying `Refines_T(u_h, u_h_hook, facts)` under `Conv_T` preserves whole-program refinement and every source contract proved under `[VERIFY]`.
- [ ] **PO.2 Vertical nanopass refinement transitivity (`[SOFT-IR-NANOPASS-COMPOSE]`):** Composing verified passes `H_1 ; H_2 ; ... ; H_n` produces a valid end-to-end refinement `TargetIR ⊑ CoreIR`.
- [ ] **PO.3 `VerifiedFacts` premise soundness (`[SOFT-IR-CORE-FACTS-SOUND]`):** Every `VerifiedFact` carrying a valid kernel receipt under the active theory identity holds on all reachable `Sem_CoreIR` states at its `siteId`, justifying verified check elision.
- [ ] **PO.4 `CoreIR` SSA dominance & boundary preservation:** Every `CoreUnit` accepted by the structural verifier has single-entry, single-exit control flow and closed SSA bindings under `Sem_CoreIR`.
- [ ] **PO.5 `lift_T` completeness & anti-forgery:** For every shipped target `T`, any unit in `TargetMap` omitted by `lift_T` or containing an unmodeled reachable instruction causes `lift_T` to return `Error` — never `Ok` with an empty or approximated function.
- [ ] **PO.6 Emission & verification cache-key sufficiency (`[SOFT-IR-CACHE]`):** Two units with equal emission cache keys under a deterministic emitter produce byte-identical target outputs; two units with equal verification cache keys have identical kernel verdicts.
- [ ] **PO.7 Target quasiquote hygiene (`[SOFT-IR-OUTPUT-QUASI]`):** Fresh target-scope renaming preserves α-equivalence and prevents capture between spliced `CoreIR` operands and hook-local registers/labels.
