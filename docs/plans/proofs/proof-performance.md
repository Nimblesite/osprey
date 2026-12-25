# High-Priority Plan: Proof Kernel & Emitted-IR Verification Performance [PROOF-PERF]

**Open issues:** [#529](https://github.com/Nimblesite/osprey/issues/529) `decide` theorem takes over 50x longer than Lean's kernel

**Priority:** P0 (CI critical path & timeout risk — `Tests: proof kernel and emitted IR (ownership runtime, safety)` in [run 47617749200 / job 145983378898](https://github.com/Nimblesite/osprey/actions/runs/47617749200/job/145983378898) took **23m 28s** against a 25m timeout ceiling).
**Status:** Plan only (not yet implemented).
**Contracts:** [spec 0055](../../specs/language/0055-ProofKernelAndLeanBridge.md) · [IR-LEAN](../../specs/tooling/IrToLean.md) · [PROOF-COVERAGE-RATCHET](../../specs/tooling/ProofCoverage.md) · [CI reliability](../delivery/ci-reliability.md).

## Goal

Cut emitted-IR and proof-kernel CI critical-path wall time from **22+ min to ≤5 min** and cut total proof GitHub Actions runner-minutes by **≥70%**, while keeping **100%** of kernel soundness guarantees, all three checker backends (`gc`, `arc`, `wasm32`), all LLVM IR mutation rejections, and the `[PROOF-COVERAGE-RATCHET]` floor intact (zero weakened checks, zero raised timeouts).

## Measured Baseline (PR #489, run `47617749200`, 2026-12-06)

All 8 proof jobs started concurrently at `06:31:05Z` on 4-vCPU `ubuntu-latest` runners:

| CI Job | Gates / Backends | Measured Wall Time | Status vs 25m Limit |
|---|---|---:|---|
| `Tests: proof kernel and emitted IR (ownership runtime, safety)` (`145983378898`) | `_test_gate_ownership-runtime-ir-lean` (16 thms × 3 + 4 mutants) + `_test_gate_safety-ir-lean` (13 thms × 3 + 3 mutants) | **23m 28s** | 92s under 25m timeout |
| `Tests: proof kernel and emitted IR (ownership, ARC codegen)` | `_test_gate_ir-lean` + `_test_gate_arc-codegen-ir-lean` | **17m 37s** | Critical path #2 |
| `Tests: proof kernel and emitted IR (bounds, arc)` | `_test_gate_bounds-phi-ir-lean` (`arc`) | **15m 36s** | Critical path #3 |
| `Tests: proof kernel and Lean speed gate` | `proof-export`, `openai`, `lean-core`, `math`, `fiber`, `compiler-passes` | **13m 33s** | Heavy mixed job |
| `Tests: proof kernel and emitted IR (bounds, gc)` | `_test_gate_bounds-phi-ir-lean` (`gc`) | **10m 34s** | Slow single gate |
| `Tests: proof kernel and emitted IR (bounds, wasm)` | `_test_gate_bounds-phi-ir-lean` (`wasm`) | **8m 43s** | Slow single gate |
| `Tests: proof kernel and emitted IR (ARC runtime)` | `_test_gate_arc-ir-lean` | **3m 46s** | Fast |
| `Tests: proof kernel and emitted IR (fiber)` | `_test_gate_fiber-ir-lean` | **2m 09s** | Fast |
| **Total proof spend per PR** | **8 runners** | **~96 runner-min** | **Critical path 23m 28s** |

## Root Causes Identified

1. **Redundant full-closure replay per theorem (`scripts/proof/replay.sh:4-18`):** `check-batch.{gc,arc,wasm}` accepts a batch of `<file>\t<theorem>` lines, yet `replay()` spawns **three brand-new OS processes per single theorem** (`check-batch.gc`, `check-batch.arc`, `node ... check-batch.wasm`). Worse, each theorem exports its **entire transitive Lean dependency closure** (`Init`, `Std`, `LlvmSubset`, `EmittedOwnRt`, etc.), so `ownership-runtime-ir-lean` (16 theorems) and `safety-ir-lean` (13 theorems) re-parse and re-verify the **exact same shared environment 87 times** inside one job.
2. **Per-theorem `lean4export` invocations (`scripts/proof/*-ir-lean.sh`):** Each gate spawns `lean4export` once per theorem (16× in `ownership-runtime-ir-lean.sh`, 13× in `safety-ir-lean.sh`), reloading `.olean` files from disk and re-serializing shared declarations dozens of times.
3. **Osprey proof kernel hot-path cost (`src/osprey/examples/proof/kernel/src/`):** Symbolic evaluation of `LlvmSubset` functions (`growWhen`, `safeGet`, `tracked_drop`, `arc_request`, `safeSquare`) drives heavy WHNF/iota-reduction (`reduce.ospml`), definitional equality (`infer.ospml`), environment lookup (`env.ospml`), and NDJSON parsing (`exportjson.ospml`). Replaying `bounds` alone takes 8–15 min per backend, and `arc` runs ~1.5× slower than `gc` due to ARC retain/release traffic on term trees.
4. **Serial mutation testing (`reject()` in `ownership-runtime-ir-lean.sh`, `safety-ir-lean.sh`, etc.):** Each mutant runs `mlir-translate` → `ir_lean` → `lean EmittedOwnRt.lean` → `lean EmittedOwnershipRuntime.lean` **serially** (4 mutants in `ownership-runtime` + 3 in `safety` = 7 serial full-module Lean builds) instead of in parallel via `spawn`/`await_all`.
5. **Repeated tool compilation across all 8 proof jobs (`scripts/make/proof.mk` & `scripts/proof/*-ir-lean.sh`):** Every gate script compiles `src/osprey/examples/proof/ir_lean` from scratch (7× per PR), and every matrix job compiles `check-batch.{gc,arc,wasm}` and builds the WASI runtime archive from scratch instead of downloading prebuilt artifacts from `Build`.
6. **Severe CI shard imbalance (`.github/workflows/ci.yml:778-796`):** `ownership runtime, safety` bundles two heavy gates (29 theorems × 3 backends + 7 serial mutants = 22m+) on one runner while `fiber` (2m09s) and `ARC runtime` (3m46s) finish in under 4 minutes.

---

## Execution Plan (Ordered by ROI)

### Phase 1 — Eliminate redundant work in the harness & CI (10× faster turnaround, low risk)

- [ ] **[PROOF-PERF-BATCH-ENV] Incremental shared-environment replay per gate module.**
  - Extend `src/osprey/examples/proof/batch` (reusing the incremental-environment pattern already proven in `src/osprey/examples/proof/ledger`) so one `check-batch.{gc,arc,wasm}` process checks a gate's shared transitive dependencies (`Init` / `Std` / `LlvmSubset` / `Emitted*`) **once** per backend and verifies all target theorems of the module on top of that checked environment.
  - Update `scripts/proof/replay.sh` to feed all theorems of a gate to one `check-batch` invocation per backend (preserving per-theorem `PASS <theorem> | axioms: <exact-set>` output and exact axiom verification).
  - Acceptance: `EmittedOwnershipRuntime` (16 theorems) and `EmittedSafetyChecks` (13 theorems) each parse and check `LlvmSubset` once per backend instead of 16×/13×; wall time for `_test_gate_ownership-runtime-ir-lean` + `_test_gate_safety-ir-lean` drops by ≥50%, and all positive + corrupted-certificate tests pass across `gc`, `arc`, and `wasm32`.

- [ ] **[PROOF-PERF-EXPORT-ONCE] Single `lean4export` pass per gate module.**
  - Export all target theorems of a gate module in a single `lean4export` invocation (deduplicating shared declarations into one NDJSON stream or a shared base + thin per-theorem delta), removing 29 separate `.olean` loads in `ownership-runtime-ir-lean.sh` and `safety-ir-lean.sh` and applying the same helper across all 7 `scripts/proof/*-ir-lean.sh` gates.
  - Acceptance: `lean4export` runs once per gate (not once per theorem); exported declarations are verified by `test-proof-export.mjs` and replayed identically by `gc`, `arc`, and `wasm32`.

- [ ] **[PROOF-PERF-PARALLEL-MUTANTS] Parallelize LLVM IR mutant rejection across all IR-to-Lean gates.**
  - Run `reject()` calls through `spawn`/`await_all` in `scripts/proof/ownership-runtime-ir-lean.sh`, `scripts/proof/safety-ir-lean.sh`, `scripts/proof/ir-lean.sh`, `scripts/proof/arc-ir-lean.sh`, `scripts/proof/arc-codegen-ir-lean.sh`, `scripts/proof/bounds-phi-ir-lean.sh`, and `scripts/proof/fiber-ir-lean.sh` (each mutant already writes into its own `$out/mutations/$fault` directory).
  - Where Lean checks a single mutated theorem, verify whether a thin wrapper importing only the mutated module and stating the affected theorem(s) rejects at the exact same kernel error without re-elaborating unrelated theorems.
  - Acceptance: All 7 gates run their mutants concurrently with `PROOF_JOBS`, every mutant still fails at the exact expected theorem via `kernel_rejected_at`, and mutant phase wall time drops ≥2.5× on 4-core CI runners.

- [ ] **[PROOF-PERF-PREBUILT-TOOLS] Build `ir_lean` and `check-batch.{gc,arc,wasm}` once in `Build`.**
  - Compile `ir_lean` and `check-batch.{gc,arc,wasm}` once in the `Build` job (or a single `proof-tools` prep job) and upload them in the build artifact consumed by all proof shards (`scripts/make/proof.mk` skips recompilation when `OSPREY_PREBUILT=1` and the binary is present).
  - Remove per-gate `"$1" "$root/src/osprey/examples/proof/ir_lean" --compile ...` from all 7 `scripts/proof/*-ir-lean.sh` scripts (accepting `IR_LEAN_BIN` with fallback to local compile).
  - Acceptance: Zero duplicate `ir_lean` or `check-batch` compiles across the 8 CI proof shards; saves ~10–15 runner-minutes per PR.

- [ ] **[PROOF-PERF-CI-SHARDS] Rebalance `.github/workflows/ci.yml` proof shards by measured p95 runtime.**
  - Split `emitted IR (ownership runtime, safety)` into separate shards (or pack `fiber` + `ARC runtime` together at ~6m and give `ownership-runtime` and `safety` their own shards) so no single proof job exceeds 8–10 min p95 even before kernel optimizations.
  - Lower `timeout-minutes` on proof jobs to `1.5×` the new measured max per [ci-reliability.md](../delivery/ci-reliability.md).
  - Acceptance: Every proof shard completes in ≤8 min on `ubuntu-latest`, and the proof-coverage cross-check (`Tests: formal verification coverage`) still verifies exact theorem counts against `formal_verification` in `coverage-thresholds.json`.

---

### Phase 2 — Profile and optimize the Osprey proof kernel & compiler output (3×–10× faster per theorem)

- [ ] **[PROOF-PERF-PROFILE] Establish a reproducible CPU & allocation profile of `check-batch`.**
  - Profile `check-batch.gc`, `check-batch.arc`, and `check-batch.wasm` on the top 3 slowest proofs (`EmittedBoundsPhi.growWhen`, `EmittedBoundsPhi.safeGet`, `EmittedOwnershipRuntime.drop_moving_handover`) using `osprey --profile` and native profiler (`samply` / `perf`), plus instrument reduction counts (WHNF steps, `defEq` calls, `env` lookups, NDJSON parse time, ARC retain/release traffic).
  - Commit a benchmark harness script (`# osprey: flavor=python`, run with `osprey`) under `scripts/proof/` printing a per-phase breakdown table (parse / env-load / infer / defEq / WHNF / total).
  - Acceptance: Profile report names the top 5 functions accounting for ≥80% of CPU time and explains the `arc` vs `gc` gap (`15m36s` vs `10m34s` on `bounds`).

- [ ] **[PROOF-PERF-KERNEL-HOTPATH] Optimize the proof kernel hot paths without weakening soundness.**
  - Target the profiled bottlenecks in `src/osprey/examples/proof/kernel/src/`:
    - `reduce.ospml` / `infer.ospml`: memoize WHNF / `defEq` results for closed subterms, add cheap structural/pointer equality fast-paths before unfolding definitions, and optimize recursor/iota reduction (`recursor.ospml`) and natural-number/bitvector literal reduction (`natural.ospml`, `numeric.ospml`).
    - `env.ospml` / `telescope.ospml`: ensure O(1)/O(log N) map lookup for declarations and avoid repeated O(N) list scans or copies during substitution (`term.ospml`).
    - `exportjson.ospml` / `export.ospml`: eliminate unnecessary intermediate string/list allocations when decoding NDJSON terms and declarations.
    - Compiler-side (`osprey-codegen` ARC/Perceus): inspect why `check-batch.arc` runs ~1.5× slower than `check-batch.gc` on `bounds` (`15m36s` vs `10m34s`) and eliminate unnecessary ARC refcount churn on immutable kernel AST traversal.
  - Acceptance: `bounds` (`gc`, `arc`, `wasm32`) drops from 8–15 min to ≤2–3 min per backend; `arc` is within 1.15× of `gc`; all 51 OpenAI proofs, 525 Lean-core proofs + 1,050 corruption rejections, Unicode checks, Mathlib `Function.Bijective.comp`, and every emitted-IR mutant rejection remain 100% green.

---

### Phase 3 — Lock in performance permanently

- [ ] **[PROOF-PERF-BUDGET-GATE] Add deterministic proof-work regression budgets.**
  - Add a deterministic test (in `osprey-cli` or `scripts/proof/`) asserting upper bounds on **work units** (parsed declaration count per gate, WHNF/reduction steps on a representative emitted-IR theorem, and `lean4export` invocations per gate) — never flaky wall-clock assertions.
  - Verify `make -C src/osprey/examples/proof proof-coverage` matches `formal_verification` in `coverage-thresholds.json` with zero lost proofs (`[PROOF-COVERAGE-RATCHET]`, `[PROOF-COVERAGE-CROSSCHECK]`).
  - Acceptance: CI fails if a future change reintroduces redundant per-theorem environment replays or super-linear reduction blowup, and total PR proof wall time stays ≤5 min.

## Error-model replay

Moved from the error-model plan when v0.41.0 shipped.

- [ ] Speed proof replay. The error-model files timed here are hand-written models that nothing ties to the compiler, and they are to be deleted; the times still show where the kernel is slow. Measure exporter, kernel checking, Wasm startup and mutant compilation separately. Prove integer reductions at all admitted widths. The ARC batch prototype checks all nine `TryFinally` roots in 0.02 s versus 0.12 s individually and rejects missing and non-theorem roots. The nine exact names and axiom sets also match on GC and Wasm. `9bc989890` batches public roots with isolated mutants. The first five modules passed all 456 replays. The GC `GpuTryProofs` replay hit the 300 s deadline. A 3.66 MB export parsed its 68,654 header and index rows in 0.30 s. Checking the original prefix through row 58,506 took 1.95 s. Adding only the `gpu_try_exact_host_equivalence` declaration at row 58,507 exceeded 20 s. Extracting its 15 constructor proofs into auxiliary lemmas still exceeded 40 s on GC with the same axiom set. On ARC, a synthetic three-let export replayed in 0.01 s and its 22-let variant exceeded 25 s. `Infer::letIn` substitutes into the whole body before inference, duplicating nested terms. A scratch checker first infers under an abstract binder and substitutes into the resulting type. On a warmed ARC run, 22 nested lets replayed in 0.01 s while the original exceeded 8 s. Dependent and shadowed controls pass on all three kernels and a bad proof still fails. Removing the fallback rejects the dependent control. The GPU batch still exceeded 70 s on GC. Prove the implementation satisfies typed substitution before integrating it. The emitted ARC codegen proofs replayed in batches with all 43 exact root/axiom pairs on both ARC and Wasm. A four-root Wasm control took 5.46 s batched and 15.02 s per root. The 39-root GC batch timed out, so measure GC grouping separately and preserve all original checks. [Lean4Lean, Lemma 1](https://drops.dagstuhl.de/storage/00lipics/lipics-vol384-types2025/html/LIPIcs.TYPES.2025.2/LIPIcs.TYPES.2025.2.html) Verify one fresh environment per module with exact per-root identities and axiom sets on all backends, and keep each mutant isolated with its rejection reason.
