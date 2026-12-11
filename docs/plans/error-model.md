# One error model: Results and aborts — [ERR-MODEL]

**Target design [ERR-MODEL-SEVEN].** Accepted by three TMC reviewers; this is the single implementation plan. Other plans link here and do not repeat its items.

The contract lives in [`Result`](../specs/language/0004-TypeSystem.md#resultt-e--err-result), [Pattern Matching](../specs/language/0007-PatternMatching.md#handling-a-failure--err-match), [Arithmetic Effects](../specs/language/0037-ArithmeticEffects.md), [Algebraic Effects](../specs/language/0017-AlgebraicEffects.md), [Fibers](../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline) and [GPU kernel failures](../specs/runtime/0034-GPUComputation.md#kernel-failures--gpu-kernel-failure). Evidence: [proofs, probes and sources](../research/error-model-evidence/README.md); rejected drafts: [history](error-model-history.md).

## How to work it

- Each item lands test first: a failing test, then the fix, then an Osprey-kernel proof of the emitted IR where one reaches it ([PROOF-COVERAGE-IR]). Tick the box in the same commit.
- Claim a section on TMC before starting it; one agent per section. Sections in the same lane run in parallel once their dependency is ticked.

| Order | Section | Needs | Lane |
| --- | --- | --- | --- |
| 0 | [Needs sign-off](#needs-sign-off) | — | — |
| 1 | [Results](#results) | — | A |
| 2 | [Abort lowering](#abort-lowering) | Results | B |
| 3 | [`try` and the sealed `Arith`](#try-and-the-sealed-arith) | Abort lowering | B |
| 3 | [Pattern checks and lints](#pattern-checks-and-lints) | Results | A |
| 3 | [GPU](#gpu) | Results | C |
| 4 | [Effects](#effects) | Abort lowering | B |
| 5 | [Multishot](#multishot) | Effects, `try` | B |
| 5 | [Fibers, C callbacks and deadlines](#fibers-c-callbacks-and-deadlines) | Effects | C |
| 6 | [Docs and gate](#docs-and-gate) | all | A |

## Needs sign-off

The signed Draft 7 (`a7f5b1eea`) leaves these undefined or was changed after signing. No code depends on them until all three reviewers accept an answer.

- [ ] Spelling of an `extern` declared total (Draft 7 rule 12 requires the declaration, not its syntax).
- [ ] Type and unit of `d` in `spawn(deadline: d)` (the signed example writes `50ms`; Osprey has no duration literal), and the type of `token` in `spawnDaemon(token)`.
- [ ] `GpuKernelError` in [GPU-KERNEL-FAILURE](../specs/runtime/0034-GPUComputation.md#kernel-failures--gpu-kernel-failure) (`eb4f3bc40`) against rule 10's `ArithFault`.
- [ ] `try … finally`: the signed `withConnection` example spells `try { … } finally { … }`; no grammar has it. Proposed: desugar to the `Arith` handler's `finally` clause, kernel-proved in [`TryFinallyProofs.lean`](../research/error-model-evidence/TryFinallyProofs.lean).
- [ ] A rule stopping a `_` arm covering cases of `E` inside `Failure`, with no error-type keyword ([ERR-MATCH] open note).

## Results

- [ ] `Result` constructors become `Success { value }` / `Failure { error }` in the compiler, prelude, every flavor, tests and examples; `Error { message }` is deleted.
- [ ] `?:` desugars to `Failure { error: _ }` (`desugar.rs` `result_default`); add `orDefault`, `discardError`, `mapError` (`orFail` is user code, [BLOCK-USE-RESULT]); delete `toOption`.
- [ ] `Option<T>` is the prelude type; Python flavor's `None` (`Unit` today) becomes `Option<T>.None` ([FLAVOR-PYTHON-FUNCTIONS]); `input()` returns `Option<string>`.
- [ ] `checkedAdd/Sub/Mul` return `Result<int, ArithFault>`.

## Abort lowering

- [ ] `never` bottom type; abort operations return it.
- [ ] `try` lowers to the operand's operations with one local exit per fault, no handler frame ([planned IR](../research/error-model-evidence/compare/planned.ll), proved in [`PlannedChecks.lean`](../research/error-model-evidence/compare/PlannedChecks.lean)).
- [ ] User aborts compile by evidence passing (`ctx*`, Xie and Leijen ICFP 2021), not `_setjmp` ([`bench_memory_modes.c`](../research/error-model-evidence/bench_memory_modes.c)); every exit releases its captured environments.
- [ ] No runtime abort or exit ([FAILURE-EXPLICIT]): drop the WASI libc `abort` import; the wasm32 dead wait (status 70) diverges.

## `try` and the sealed `Arith`

- [ ] `try` keyword: precedence above `?:`, below every other binary operator; block form; desugared to the handler with no AST node. Diagnostic for `try a + b == Success { … }`. `attempt(…)` in Python, TypeScript and Dart.
- [ ] `withConnection` (`try { … } finally { … }`) releases exactly once on GC, ARC and ownership, after its [sign-off](#needs-sign-off).
- [ ] `Arith` becomes a sealed abort with `ArithFault { kind }`; delete value-mode `Arith`, `handle Arith`, policies, `exactArithmetic`, `wrappingArithmetic` and every policy in examples and tests.
- [ ] Kind bugs: `intDiv` by zero raises the remainder operation (`intDiv` in `builtin_docs_core.rs`); float `%` by zero raises the divide operation.
- [ ] Debug builds and `--arith-trace` record the last raise site beside the value.
- [ ] Dart integer `+ - *` desugar to `wrap*`, double `/` to `floatDiv` ([FLAVOR-DART-ARITH]).

## Pattern checks and lints

- [ ] [ERR-MATCH]: value-based check that no catch-all reaches a `Failure` (usefulness per taken-apart position, Maranget JFP 2007). TypeScript `case "failure"` and Python `case Failure:` lower to `Failure { error: _ }`, not a binding (TypeScript `variant_pattern`).
- [ ] [ERR-LINT-UNUSED], default `warn`.

## Effects

- [ ] User abort arms (`unimplemented_abort` in `osprey-types/src/multiplicity.rs` rejects them).
- [ ] Aborts run every pending `finally` and release captured environments: `emit_cleanup_fn` in `finally.rs`, `run_innermost_finalizer` in `effects_runtime.c`, `__manyAnswer` in `many/helpers.rs`.
- [ ] `finally` performs no control operation and has no `div`; stop swallowing aborts in `__manyFinally` (`many/helpers.rs`) and `abandon_body` (`effects_coro.c`).
- [ ] Generative effect identity; effects private unless exported; no prelude failure effect or `reflect`.
- [ ] `handle E as cap` instances; delete the `instance` expression (`infer_instance` in `handler_scope.rs`); second-class instances and capturing closures. `kill_instance_site_collision.osp` becomes a compile error.
- [ ] `resume` second-class.

## Multishot

- [ ] Fallible arithmetic legal in a `many` region (`probe_many_arith_outer.osp`).
- [ ] Abort handlers reinstalled per resumption with fresh instances (`step_builtin` in `many/sequence.rs`, `generic_errors` in `many/helpers.rs`, `handler` in `many/escape.rs`).
- [ ] Enforce the [multishot examples](../specs/language/0017-AlgebraicEffects.md#handler-obligations--multi-handle) in compiled code, including rejection across `finally` and exactly one release when the handler is inside.

## Fibers, C callbacks and deadlines

- [ ] Reject `spawn` bodies and C callbacks with an unhandled abort, `once` or `many`; C-entry thunk for foreign threads.
- [ ] Fix the fiber use-after-free (`kill_fiber_escape_uar.osp`), including captured handler environments.
- [ ] `div` effect and termination check; `div` rejected in arms, `finally`, C callbacks and GPU kernels (`kill_handler_arm_runs_forever.osp`).
- [ ] `spawn(deadline: d)`, `spawnDaemon(token) e`, `DeadlineExceeded`, back-edge and call polls, expiry-wins commit, deadline-aware blocking primitives; delete `within`.
- [ ] Runtime service bound `Q` per step, so the elapsed-time theorem in `FiberDeadlineService.lean` applies.
- [ ] IR-to-Lean proof of the emitted poll (today only [planned IR](../research/error-model-evidence/compare/PlannedChecks.lean)).

## GPU

- [ ] Combinators handle their kernel's `Arith` and return `Result` with the same `ArithFault` kind on host and device; lowest failing index wins.
- [ ] Thread-private first-fault words, early return with safe divisor `1`, loop exit, 32-bit `atomic_min` dispatch word, chunks of `2^30 - 1` lanes.
- [ ] Bugs: overwriting `osprey_fault` (`gpu_device_lib.metal`); `osprey_div` records the remainder fault; missing `lane_fault` breaks in `gpuFilter/Fold/Scan` (`filter_entry`, `accumulating_entry` in `gpu_device/entries.rs`); `strstr(source, "fault")` (`scanned_may_fault` in `gpu_runtime.c`); host loop aborts past `operation.finish` (`map_into` in `osprey-codegen/src/gpu.rs`).

## Docs and gate

- [ ] Port the book (`docs/book` chapters 2, 7, 8, 10, 11) and website docs and blog posts (`Error { message }`, `checkedMul`, `Arith` handlers) and delete their scope notes.
- [ ] Every program in [probes](../research/error-model-evidence/probes/) behaves as the specs say on `gc`, `arc` and `wasm32`, and the planned-IR theorems hold on emitted IR.
