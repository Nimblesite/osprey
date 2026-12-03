# Formal Verification Maxxing Report

Branch: `formal-verification-maxxing` (branched from `main` @ `9238b7f3c`).

Every proof below was compiled with Lean `4.25.0` (`-DwarningAsError=true`), exported with `lean4export`, **replayed in Osprey's own proof kernel** across all three backends (`gc`, `arc`, `wasm32`) with pinned/zero axioms, and **mutation-tested** so broken LLVM IR or broken Lean specs lose their theorems in Lean's kernel.

---

## 1. Real Memory-Safety Bugs Caught & Fixed During Formal Audit

Auditing the C runtime to write exact Lean refinement specs uncovered **4 real memory-safety / UB bugs**, all verified red-before-fix under `-fsanitize=undefined`:

| # | File | Bug | Fix |
|---|---|---|---|
| 1 | [memory_arc.c](../../src/toolchain/compiler/runtime/memory_arc.c) | `osp_retain` checked `h->rc >= 0`, allowing a stale pointer to a parked recycling-pool block (`rc == 0`, slot kept in registry) to be **resurrected** (`0 -> 1`) while still in `g_arc_pool`, causing immediate aliasing / UAF on next alloc. | Changed guard to `h->rc > 0`. |
| 2 | [memory_arc.c](../../src/toolchain/compiler/runtime/memory_arc.c) | `osp_retain` executed `h->rc++` on signed `int32_t` without saturation — signed integer overflow UB at `INT32_MAX`. | Saturate `INT32_MAX` to immortal (`-1`): `h->rc = (h->rc == INT32_MAX) ? -1 : (h->rc + 1)`. |
| 3 | [memory_arc.c](../../src/toolchain/compiler/runtime/memory_arc.c) + [memory_tracked_heap.h](../../src/toolchain/compiler/runtime/memory_tracked_heap.h) | `OSP_HEAP_DROP_LAST(h)` (`rc >= 0 && --rc == 0`) underflowed parked blocks (`rc == 0 -> -1`, immortalizing them) in `arc_drop_hdr`, and `osp_arc_free` (`rc >= 0`) double-freed parked blocks onto `g_arc_pool`. | Changed both guards to `rc > 0`. |
| 4 | [memory_ownership.c](../../src/toolchain/compiler/runtime/memory_ownership.c) | `own_share_handle` executed `h->rc + 1` on signed `int32_t` without saturation — signed overflow UB at `INT32_MAX`. | Saturate `INT32_MAX` to immortal (`-1`). |

Regression test added in [memory_arc_tests.c](../../src/toolchain/compiler/runtime/memory_arc_tests.c) (`t_parked_and_rc_saturation`, 678,441 assertions passing under `-fsanitize=undefined`).

---

## 2. Extensions to Osprey's `ir_lean` & `LlvmSubset` Pipeline

We extended Osprey's own LLVM IR -> MLIR -> `@osprey/xdsl` -> Lean 4 -> Osprey proof kernel pipeline so it can verify real `--memory=arc` codegen, checked arithmetic, bounds-checked lists, and compiled C runtimes:

- **`@osprey/xdsl`** — [attrs.py](../../src/osprey/packages/xdsl/src/attrs.py): added `dense_elements` parsing for `dense<[...]> : vector<...>` attributes (`llvm.switch` case tables).
- **`ir_lean`** — [main.py](../../src/osprey/examples/proof/ir_lean/src/main.py), [emit.py](../../src/osprey/examples/proof/ir_lean/src/emit.py), [ops.py](../../src/osprey/examples/proof/ir_lean/src/ops.py):
  - `--allow-declared` mode for verifying compiled C runtime units against Lean `CallFn` helper models while keeping default compiler-IR mode strict.
  - ARC externs: `osp_retain`, `osp_release`, `osp_release_unique`.
  - List-bounds externs: `osprey_list_in_bounds`, `osprey_list_get`.
  - Checked-arithmetic & control-flow ops: `llvm.intr.sadd.with.overflow`, `llvm.intr.ssub.with.overflow`, `llvm.intr.smul.with.overflow`, `llvm.extractvalue`, `llvm.mlir.addressof`, `llvm.intr.smax`, and `llvm.switch`.
- **`LlvmSubset`** — [Syntax.lean](../../src/toolchain/benchmarks/proof/tools/LlvmSubset/Syntax.lean), [Memory.lean](../../src/toolchain/benchmarks/proof/tools/LlvmSubset/Memory.lean), [Force.lean](../../src/toolchain/benchmarks/proof/tools/LlvmSubset/Force.lean), [Exec.lean](../../src/toolchain/benchmarks/proof/tools/LlvmSubset/Exec.lean), [Ledger.lean](../../src/toolchain/benchmarks/proof/tools/LlvmSubset/Ledger.lean):
  - Added per-block `rc : Nat` + `setRc` + `retainVal` + `releaseVal`, proved `retainVal_preserves` and `releaseVal_preserves` so **`LlvmSubset.run_follows_ledger`** holds for all `--memory=arc` programs too.
  - Added `Val.pair`, `OvfOp`, `evalOvf`, `extractVal`, `BinOp.smax`, `Term.switch`, `inBoundsOf`, `getAt` + `Preserves` proofs.
  - Replaced `WellFounded.fix`-backed `Nat.land`/`Nat.lor`/`Nat.xor` and slow `Int.bmod`/`Int.decLt` paths with structural `intLt`/`intLe`, fast in-range `wrap`, and fuel-bounded `natAnd`/`natOr`/`natXor` — eliminating `propext` from `LlvmSubset` evaluation so `kernel_rfl` theorems over emitted LLVM IR now replay with **`axioms: none`**!

---

## 3. All New Lean Proofs & Scripts

### A. Perceus ARC Runtime (`memory_arc.c`)
- **State machine**: [ArcLifetime.lean](../../src/toolchain/benchmarks/proof/tools/ArcLifetime.lean)
  - Proves `parked_is_absorbing`, `parked_never_reclaims`, `immortal_is_absorbing`, `immortal_never_reclaims`, `reclaim_iff_last_release`, `no_double_reclaim`, `immortal_forever`, `retain_at_max_saturates` (**zero axioms**), and `alloc_balanced_release_reclaims_once` (`propext`).
- **Compiled LLVM IR proof**: [EmittedArcRuntime.lean](../../src/toolchain/benchmarks/proof/tools/EmittedArcRuntime.lean)
  - Translates clang `-O2 -fno-inline` LLVM IR of `osp_retain`, `tracked_drop`, and `arc_drop_hdr` via `ir_lean`.
  - Proves **29 theorems** covering null, foreign, parked (`rc = 0`), all immortals (`∀ k, Int.negSucc k`), saturation (`INT32_MAX -> -1`), last-owner reclaim, non-last decrement, strict lock discipline (`lockDepth == 0` on exit, `lockDepth == 1` on reclaim), and refinement to `ArcLifetime.step` / `ArcLifetime.reclaims`.
- **Gate & mutants**: [arc-ir-lean.sh](../../scripts/proof/arc-ir-lean.sh) — replays all 38 theorems across `gc`/`arc`/`wasm32` and rejects **5 LLVM IR mutants** (`resurrect-parked`, `early-free`, `leak-drop`, `no-saturation`, `missing-unlock`).

### B. Ownership Runtime & Allocation Guards (`memory_ownership.c` + `arc_request`)
- **Compiled LLVM IR proof**: [EmittedOwnershipRuntime.lean](../../src/toolchain/benchmarks/proof/tools/EmittedOwnershipRuntime.lean)
  - Translates clang `-O2 -fno-inline` LLVM IR of `tracked_drop`, `osp_retain`, `own_share_handle`, and `arc_request` via `ir_lean`.
  - Proves **20 theorems** covering the 6-state ownership header machine (`OWNED=1`, `MOVING=2`, `SHARED=3`, `HELD+n=16+n`, `parked=0`, `immortal<0`), GPU-buffer rejection, `INT32_MAX` handle saturation, and `arc_request` guards (`size < 1` string rejection, `UINT32_MAX` truncation ceiling, negative raw size clamping via `llvm.smax.i64`).
- **Gate & mutants**: [ownership-runtime-ir-lean.sh](../../scripts/proof/ownership-runtime-ir-lean.sh) — replays 16 theorems across `gc`/`arc`/`wasm32` with **`axioms: none`** and rejects **4 LLVM IR mutants** (`oversize-allowed`, `string-zero-allowed`, `broken-handover`, `broken-handle-sat`).

### C. Compiler `--memory=arc` Codegen (`single_owner.test.osp`)
- **Compiled LLVM IR proof**: [EmittedArcCodegen.lean](../../src/toolchain/benchmarks/proof/tools/EmittedArcCodegen.lean)
  - Translates `osprey --llvm --memory=arc` IR of `foeName`, `pairUp`, and `relabel` via `ir_lean`.
  - Proves `compiledArcFoeName`, `compiledArcPairUp`, `compiledArcRelabel` (exact `rc = 1` on every surviving block and zero leaks on drain), `compiledArcFoeNameOrder` (**zero axioms** — `osp_retain` strictly precedes `osp_release`), and universal ledger soundness (`compiledArcFoeNameLedger`, `compiledArcPairUpLedger`, `compiledArcRelabelLedger`).
- **Gate & mutants**: [arc-codegen-ir-lean.sh](../../scripts/proof/arc-codegen-ir-lean.sh) — replays across `gc`/`arc`/`wasm32` and rejects **4 compiler-bug LLVM IR mutants** (`missing-retain`, `leak-release`, `double-release`, `early-release`).

### D. Checked Arithmetic Overflow Safety IR (`checkedAdd`, `checkedSub`, `checkedMul`)
- **Fixture**: [checked_arith.osp](../../src/osprey/examples/proof/safety/checked_arith.osp)
- **Compiled LLVM IR proof**: [EmittedSafetyChecks.lean](../../src/toolchain/benchmarks/proof/tools/EmittedSafetyChecks.lean)
  - Proves **10 theorems** over `osprey --llvm --memory=arc` IR: in-range exact results (`Success` tag `0`), overflow rejection (`INT64_MAX + 1`, `INT64_MIN - 1`, `2^32 * 2^32` -> `Error` tag `1`, zero silent wraparound UB), and universal (`∀ a b : Int`) ledger soundness (`safeAdd_ledger`, `safeSub_ledger`, `safeMul_ledger`).
- **Gate & mutants**: [safety-ir-lean.sh](../../scripts/proof/safety-ir-lean.sh) — replays all 10 theorems across `gc`/`arc`/`wasm32` and rejects **3 LLVM IR mutants** (`invert-overflow`, `wrong-sub`, `wrong-mul`).

### E. Bounds-Checked `listGet` & Conditional ARC Phi-Join IR
- **Fixture**: [bounds_and_phi.osp](../../src/osprey/examples/proof/safety/bounds_and_phi.osp)
- **Compiled LLVM IR proof**: [EmittedBoundsAndPhi.lean](../../src/toolchain/benchmarks/proof/tools/EmittedBoundsAndPhi.lean)
  - Proves **8 theorems** over `osprey --llvm --memory=arc` IR: `safeGet` in-bounds & out-of-bounds (`i < 0`, `i == len`, empty list -> `IndexOutOfBounds` tag `2`), `safeIf_both_branches` (for **all** `xs`, `x`, and both `cond : Bool`, exact `rc = 1`, zero leaks on `true`, zero premature free on `false`), and universal ledger soundness (`safeGet_ledger`, `safeIf_ledger`).
- **Gate & mutants**: [bounds-phi-ir-lean.sh](../../scripts/proof/bounds-phi-ir-lean.sh) — replays all 8 theorems across `gc`/`arc`/`wasm32` and rejects **3 LLVM IR mutants** (`invert-bounds`, `leak-arc-branch`, `uaf-else-branch`).

### F. Compiler Analysis Passes (Borrow Exclusion, Perceus Phi-Join & Effect Rows)
- **ARC borrow & phi-join analysis**: [ArcAnalysis.lean](../../src/toolchain/benchmarks/proof/tools/ArcAnalysis.lean) (models exact `osprey-codegen/src/arc/{borrows,phi}.rs` including `borrowed_phi_arms`, `promote_phi_arm`, `move_phi_owners`, `take_phi_slots`, and the `mark` gate)
  - Proves **11 theorems** (10 with **`axioms: none`**, 1 with `propext, Quot.sound`): `rebound_never_lends`, `dead_never_lends`, `rebound_has_no_borrower`, `borrow_read_is_live`, `rodata_never_promoted`, `arm_owned_never_promoted`, `promoted_join_counted_arms_own`, `ownership_refuses_unmovable_arm`, `mark_gate_protects_outer`, `named_never_taken_by_phi`, `lent_never_taken_by_phi`.
- **Algebraic effect-row analysis**: [EffectRows.lean](../../src/toolchain/benchmarks/proof/tools/EffectRows.lean) (models `osprey-types/src/effect_rows/{validate,handlers,solver}.rs`)
  - Proves **8 theorems** (4 with `axioms: none`, 4 with `propext` only): `subsumes_refl`, `subsumes_trans`, `handle_arm_effects_escape`, `entry_valid_no_unhandled`, `discharge_removes`, `discharge_subsumes`, `handle_discharges_body`, `entry_valid_handle_complete`.
- **Gate & mutants**: [compiler-passes.sh](../../scripts/proof/compiler-passes.sh) — replays all 19 theorems across `gc`/`arc`/`wasm32` and rejects **5 mutants** (`mut-lend`, `drop-mark-gate`, `ignore-gives`, `swallow-arms`, `leaky-discharge`).

---

## 4. Build & CI Wiring

- Registered all new Lean libraries in [lakefile.toml](../../src/toolchain/benchmarks/proof/tools/lakefile.toml) (`ArcLifetime`, `ArcAnalysis`, `EffectRows`).
- Wired `_test_compiler_proofs` and `_test_ir_lean_proofs` into `.github/workflows/ci.yml` (`test-proof` job, with `mlir-21-tools` + `llvm-21`) and [proof.mk](../../scripts/make/proof.mk) while keeping `_test_proof_ci` 100% compatible with `ci-scope.test.mjs` and `ci-proof-schedule.test.mjs` (99/99 passing).
- Exposed `make -C src/osprey/examples/proof ir-lean` in [src/osprey/examples/proof/Makefile](../../src/osprey/examples/proof/Makefile).

### Reproducing Locally
```bash
# Compiler analysis passes (Lean + Osprey proof kernel, no MLIR required):
bash scripts/proof/compiler-passes.sh

# Full IR-to-Lean suite (requires mlir-translate & mlir-opt):
make -C src/osprey/examples/proof ir-lean
```
