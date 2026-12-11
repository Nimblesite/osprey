# One error model: Results and aborts — [ERR-MODEL]

**Target design [ERR-MODEL-SEVEN].** Three TMC reviewers accepted ordinary `Result` payloads, explicit `Failure` arms and the spec consolidation. Implementation is open.

The contract lives in [`Result`](../specs/language/0004-TypeSystem.md#resultt-e--err-result), [Arithmetic Effects](../specs/language/0037-ArithmeticEffects.md), [Algebraic Effects](../specs/language/0017-AlgebraicEffects.md) and [Fibers](../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline). See the [proofs, examples and sources](../research/error-model-evidence/README.md) and the [review history](error-model-history.md).

Each item lands test first: a failing test, then the fix, then an Osprey-kernel proof of the emitted IR where one can reach it ([PROOF-COVERAGE-IR]).

## Results

- [ ] `Result` constructors become `Success { value }` / `Failure { error }` in the compiler, prelude, every flavor, tests and examples; `Error { message }` is deleted.
- [ ] Port the book (`docs/book` chapters 2, 7, 8, 10, 11) and website docs and blog posts (`Error { message }`, `checkedMul`, `Arith` handlers) to Draft 7 when the compiler lands; their examples run against today's compiler.
- [ ] `checkedAdd/Sub/Mul` return `Result<int, ArithFault>`.
- [ ] [ERR-MATCH]: value-based check that no catch-all reaches a `Failure` (usefulness per taken-apart position, Maranget JFP 2007). TypeScript `case "failure"` and Python `case Failure:` lower to `Failure { error: _ }`, not a binding (TypeScript `variant_pattern`).
- [ ] `?:` desugars to `Failure { error: _ }` (`desugar.rs` `result_default`); add `orDefault`, `discardError`, `mapError` (`orFail` is user code over the user's own abort effect, [BLOCK-USE-RESULT]); delete `toOption`; reconcile Python flavor's `None` (`Unit` today) with built-in `Option<T>.None` ([FLAVOR-PYTHON-FUNCTIONS]).
- [ ] [ERR-LINT-UNUSED], default `warn`.
- [ ] [ARITH-CHECKED-FINALLY]: `try { body } finally { cleanup }` desugars to the `Arith` handler's `finally` clause; `withConnection` releases exactly once on GC, ARC and ownership.
- [ ] Find an elegant way to stop a `_` arm covering cases of `E` inside `Failure`, with no error-type keyword ([ERR-MATCH] open note). Not a blocker: [ERR-MATCH] ships with ordinary exhaustiveness inside `E`, and a stricter rule only rejects more programs.

## `try` and the sealed `Arith`

- [ ] `try` keyword: precedence above `?:`, below every other binary operator; block form; desugared to the handler with no AST node. Diagnostic for `try a + b == Success { … }`. `attempt(…)` in Python, TypeScript and Dart.
- [ ] `never` bottom type; abort operations return it.
- [ ] No runtime abort or exit ([FAILURE-EXPLICIT]): drop the WASI libc `abort` import; the wasm32 dead wait (status 70) diverges; `input()` returns `Option<string>`.
- [ ] `Arith` becomes a sealed abort with `ArithFault { kind }`; delete value-mode `Arith`, `handle Arith`, policies, `exactArithmetic`, `wrappingArithmetic` and every policy in examples and tests.
- [ ] Kind bugs: `intDiv` by zero raises the remainder operation (`intDiv` in `builtin_docs_core.rs`); float `%` by zero raises the divide operation.
- [ ] Debug builds and `--arith-trace` record the last raise site beside the value.
- [ ] Dart integer `+ - *` desugar to `wrap*`, double `/` to `floatDiv` ([FLAVOR-DART-ARITH]).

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
- [ ] `spawn(deadline: d)`, `spawnDaemon e`, `DeadlineExceeded`, `extern … ![]`, back-edge and call polls, expiry-wins commit, deadline-aware blocking primitives; delete `within`.
- [ ] Runtime service bound `Q` per step, so the elapsed-time theorem in `FiberDeadlineService.lean` applies.
- [ ] IR-to-Lean proof of the emitted poll (today only [planned IR](../research/error-model-evidence/compare/PlannedChecks.lean)).

## GPU

- [ ] Combinators handle their kernel's `Arith` and return `Result`, same on host and device; lowest failing index wins.
- [ ] Thread-private first-fault words, early return with safe divisor `1`, loop exit, 32-bit `atomic_min` dispatch word, chunks of `2^30 - 1` lanes.
- [ ] Bugs: overwriting `osprey_fault` (`gpu_device_lib.metal`); `osprey_div` records the remainder fault; missing `lane_fault` breaks in `gpuFilter/Fold/Scan` (`filter_entry`, `accumulating_entry` in `gpu_device/entries.rs`); `strstr(source, "fault")` (`scanned_may_fault` in `gpu_runtime.c`); host loop aborts past `operation.finish` (`map_into` in `osprey-codegen/src/gpu.rs`).

## Gate

- [ ] Every program in [probes](../research/error-model-evidence/probes/) behaves as the specs say on `gc`, `arc` and `wasm32`, and the planned-IR theorems hold on emitted IR.
