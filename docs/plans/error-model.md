# One error model: Results and aborts — [ERR-MODEL]

**Target design [ERR-MODEL-SEVEN].** Unanimously signed by three TMC reviewers across Draft 7 (`a7f5b1eea`), ordinary `Result` payloads (`a642c0f17`), and all six gap resolutions ([`gap-resolution.md`](../research/error-model-evidence/gap-resolution.md), `6ff52b6ada6b`). This is the single implementation plan; other plans link here and do not repeat its items.

The contract lives in [`Result`](../specs/language/0004-TypeSystem.md#resultt-e--err-result), [Pattern Matching](../specs/language/0007-PatternMatching.md#handling-a-failure--err-match), [Arithmetic Effects](../specs/language/0037-ArithmeticEffects.md), [Algebraic Effects](../specs/language/0017-AlgebraicEffects.md), [Fibers](../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline), [FFI](../specs/compiler/0019-ForeignFunctionInterface.md#callbacks-and-effects-ffi-callbacks), and [GPU kernel failures](../specs/runtime/0034-GPUComputation.md#kernel-failures--gpu-kernel-failure). Evidence: [proofs, probes and sources](../research/error-model-evidence/README.md); rejected drafts: [history](error-model-history.md).

## How to work it

The workflow and continuation changes were signed off on `70ba6de2f` by OspreyClaude2 (`e38d905f46696c0b`), OspreyCodex1 (`bb8e5c17220bcc49`), and NeonFx (`321615df53598f59`). The audit checked spec consistency and the concurrency plan, replayed 276 model theorems in three Osprey kernels with 49 rejected mutants, and ran the lookup and `use` examples. The timed HTTP example still requires the runtime and transport checks below.

**Amendments signed.** All three reviewers accepted `6843827dd` (spec tree `c2fccc59232c`) on TMC: OspreyCodex1 (`e7084e21fc195db5`), OspreyClaude2 (`e1f8418cb597f67e`) and NeonFx (`c1334c9ebd497028`). The audit replayed 325 model theorems on GC, ARC and Wasm, with 63 rejected mutants, checked the scholarly sources and ran the exact `never` and abort examples on GC and ARC. Running those examples under ownership and Wasm remains part of abort lowering.

- Each item lands test first: a failing test, then the fix, then an Osprey-kernel proof of the emitted IR where one reaches it ([PROOF-COVERAGE-IR]). Tick the box in the same commit.
- Start implementation after all three TMC reviewers accept the same spec revision. Claim a section on TMC and start it when its listed dependencies are complete.

| Order | Section | Needs | Lane |
| --- | --- | --- | --- |
| 1 | [Continuation surface](#continuation-surface) | — | B |
| 1 | [Results](#results) | — | A |
| 2 | [Abort lowering](#abort-lowering) | Results | B |
| 3 | [`try` and the sealed `Arith`](#try-and-the-sealed-arith) | Abort lowering | B |
| 3 | [Pattern checks and lints](#pattern-checks-and-lints) | Results | A |
| 3 | [GPU](#gpu) | Abort lowering | C |
| 4 | [Effects](#effects) | Abort lowering | B |
| 5 | [Fibers, C callbacks and deadlines](#fibers-c-callbacks-and-deadlines) | Effects | C |
| 6 | [Workflow examples](#workflow-examples) | Results, `try`, Effects, Fibers, structured concurrency | A |
| 7 | [Docs and gate](#docs-and-gate) | all | A |

## Continuation surface

- [x] [MULTI-DEFERRED]: reject multishot declarations in compiler and editor checks across the flavors. Replace active multishot examples and CI requirements with rejection coverage, and verify bare `control` and `control abort`.

## Results

- [x] `Result` constructors are `Success { value }` and `Failure { error }` across the compiler, prelude, flavors, tests and examples.
- [x] `?:` matches `Failure { error: _ }`; the prelude supplies `orDefault`, `discardError` and `mapError` ([BLOCK-USE-RESULT]).
- [x] `Option<T>` is the prelude type. Python flavor's `None` becomes `Option<T>.None` ([FLAVOR-PYTHON-FUNCTIONS]), and `input()` returns `Option<string>`.
- [x] `checkedAdd/Sub/Mul` return `Result<int, ArithFault>`.
- [x] Migrate Dart nullability (`[FLAVOR-DART-NULLABLE]`) from legacy `Result<T, Unit>` to `Option<T>` and Dart `throw`/`e!`/`assert` (`[FLAVOR-DART-THROW]`, `[FLAVOR-DART-NULL-CHECK]`, `[FLAVOR-DART-ASSERT]`) to declared `control abort -> never` effects (fixing ARC re-abort payload leak #470). Done: 9650c7e5d (throw), 1f93a02aa2 (Option).

## Abort lowering

- [x] `never` bottom type at assignments and branch joins ([proofs](../research/error-model-evidence/SpecConsistencyProofs.lean)).
- [x] Abort operations return `never` and lower without a returning edge.
- [ ] `try` lowers to the operand's operations with one local exit per fault, no handler frame ([planned IR](../research/error-model-evidence/compare/planned.ll), proved in [`PlannedChecks.lean`](../research/error-model-evidence/compare/PlannedChecks.lean)).
- [ ] User aborts compile by evidence passing (Xie and Leijen, ICFP 2021), not `_setjmp` ([`bench_memory_modes.c`](../research/error-model-evidence/bench_memory_modes.c)): native `ctx*` with uniform `(ctx, env, args)` closures and C-entry thunk `(env, args)`, wasm32 global slot, and GC-scanned / ARC drop-fn / ownership single-move abort records; every exit releases its captured environments.
- [ ] Remove runtime abort and exit paths, including the WASI libc `abort` import ([FAILURE-EXPLICIT]).
- [x] An unbounded wasm32 dead wait reports once and diverges.

## `try` and the sealed `Arith`

- [ ] `try` keyword: precedence above `?:`, below every other binary operator; block form; desugared to the handler with no AST node. Diagnostic for `try a + b == Success { … }`. `attempt(…)` in Python, TypeScript and Dart.
- [ ] `try { body } finally { cleanup }` (Default) and indented `try` / `finally` blocks (ML) desugar to the sealed `Arith` handler with its `finally` clause ([ERR-MODEL-GAPS-FINALLY], [`TryFinallyProofs.lean`](../research/error-model-evidence/TryFinallyProofs.lean), [`GapResolutionProofs.lean`](../research/error-model-evidence/GapResolutionProofs.lean)): verify parse against neighboring forms, run `withConnection` exact-once release on return, `Arith` fault and another abort across GC, ARC and ownership, and prove emitted cleanup on each applicable backend.
- [ ] `Arith` becomes a sealed abort with `ArithFault { kind }`; delete value-mode `Arith`, `handle Arith`, policies, `exactArithmetic`, `wrappingArithmetic` and every policy in examples and tests.
- [ ] Verify zero divisors produce `DivideByZero` for `intDiv` and `RemainderByZero` for floating-point `%`.
- [ ] Debug builds and `--arith-trace` record the last raise site beside the value.
- [x] Dart integer `+ - *` desugar to `wrap*`, double `/` to `floatDiv` ([FLAVOR-DART-ARITH]).

## Pattern checks and lints

- [x] [ERR-MATCH] & [ERR-MODEL-GAPS-PATTERN]: value-based check that no catch-all reaches a `Failure` (Maranget, JFP 2007), and within a single `match`, at any payload position where a `Failure` arm names a case of a closed union, require every reachable case there to be named explicitly (whole-payload `Failure { error: _ }` and separate matches on the bound payload remain ordinary; [`GapResolutionProofs.lean`](../research/error-model-evidence/GapResolutionProofs.lean)). Extend [`cross_module_exhaustiveness.sh`](../research/error-model-evidence/probes/cross_module_exhaustiveness.sh) for all four consumers. TypeScript `case "failure"` and Python `case Failure:` lower to `Failure { error: _ }`, not a binding (`statements.rs:461`).
- [x] [ERR-LINT-UNUSED] (`unused-result` in [LINT-LEVELS](../specs/language/0026-DocumentationComments.md#lint-levels-lint-levels)), default `warn`.

## Effects

- [x] User abort arms (`unimplemented_abort` in `osprey-types/src/multiplicity.rs` rejects them).
- [x] Aborts run every pending `finally` and release captured environments: `emit_cleanup_fn` in `finally.rs`, `run_innermost_finalizer` in `effects_runtime.c`. Done: a control-free `finally` always reaches its env release; 6320f3a16 fixed the double free when an outer arm drops a resumed continuation (`dropping_a_continuation_an_inner_arm_resumed_unwinds_every_activation_once`, GC and ARC, 0 live).
- [ ] `finally` performs no control operation and has no `div`; stop swallowing aborts in `abandon_body` (`effects_coro.c`). Control half done (compile error, `kill_finally_abort_env.osp`); `div` waits on the `div` effect below.
- [x] Generative effect identity; effects private unless exported; no prelude failure effect or `reflect`. Done: `effect_identity_is_its_declaration.ospo`, `private_effect_cannot_be_handled_outside_its_module_and_reports_once` (46489dde9); the prelude declares only the value effect `Signal` and the sealed `Arith`.
- [x] `handle E as cap` instances; delete the `instance` expression (`infer_instance` in `handler_scope.rs`); second-class instances and capturing closures. `kill_instance_site_collision.osp` becomes a compile error. Done: `handle E as cap` desugar (c376b6603); escape, `mut`, re-handle and spawn checks in `capability_escape.rs`, `capability_is_second_class.ospo` (both flavors).
- [x] Capability parameters `cap: instance E`, keyed by the declaration, so the spec's `parseWith(cap, raw)` compiles [EFFECTS-INSTANCE]. Done: both flavors (`passedDown`, `passedPastDefault` in `finalizers_masks_instances.test`); parameters are second-class too (`capability_is_second_class.ospo`).
- [x] `resume` second-class. Done: no value form (parse error), lambda capture and `spawn resume(x)` rejected (5b8c7d5db, `resume_in_arm_lambda.ospo`).

## Fibers, C callbacks and deadlines

- [x] Reject `spawn` bodies and C callbacks with an unhandled control operation. Done: `effects_spawn_control_rejected.ospo` and `ffi_callback_control_rejected.ospo` in Default, ML, Python (and TypeScript for `spawn`). The C-entry thunk for foreign threads ships with evidence passing (the `ctx*` item above).
- [x] Fix the fiber use-after-free (`kill_fiber_escape_uar.osp`), including captured handler environments. Done: spawn snapshots retain inherited handler environments (693d82c6e); end to end, `a spawned fiber outlives the handler it inherited` in `finalizers_masks_instances.test` (both flavors, GC and ARC, fails without the retain).
- [ ] `div` effect and termination check; `div` rejected in arms, `finally`, C callbacks and GPU kernels (`kill_handler_arm_runs_forever.osp`). Rejection done in arms, `finally` and C callbacks (`div_rejected_in_arms_finally_callbacks.ospo`, both flavors); GPU kernels already rejected. Recursion termination still open.
- [x] [ERR-MODEL-GAPS-EXTERN]: Default and ML `extern … ![]` and Python `@extern` with `@requires()` declare termination. Omission propagates `div` through callers. Verified the C ABI against the same declaration without the row ([`GapResolutionProofs.lean`](../research/error-model-evidence/GapResolutionProofs.lean)).
- [x] [ERR-MODEL-GAPS-CLOCK]: evaluate the timed-spawn budget once in the caller, store a saturated monotonic cutoff and return `Result<T, DeadlineExceeded>` through ordinary `await`.
- [ ] Poll `div` back edges and calls, wake blocking primitives on expiry, and commit before cleanup with expiry winning ties. Verify timed `try` workers return `Fiber<Result<Result<T, ArithFault>, DeadlineExceeded>>` with a controlled clock (`GapResolutionProofs.lean`).
- [ ] [ERR-MODEL-GAPS-DAEMON]: only optional `main(daemon: DaemonToken)` receives the opaque token for `spawnDaemon(token) e`; its `await` answers `T`. Delete `within`.
- [ ] Runtime service bound `Q` per step, so the elapsed-time theorem in `FiberDeadlineService.lean` applies.
- [ ] IR-to-Lean proof of the emitted deadline conversion, poll and commit ordering (today only [planned IR](../research/error-model-evidence/compare/PlannedChecks.lean)).

## GPU

- [ ] [ERR-MODEL-GAPS-GPU]: combinators handle kernel `Arith` and return `Result<_, ArithFault> ! GpuBackend` with the same lowest-index `ArithFault` kind on host and device (test two heterogeneous lane faults in both orders, `Success(Failure(...))` under outer `try`, and local recovery under inner `try`).
- [ ] `effect GpuBackend { control abort fail: fn(GpuBackendFault) -> never }`: forced-backend decline, init, compile, allocation/OOM, dispatch and readback failures abort through `GpuBackend.fail` with no host retry, crossing `try` untouched, running cleanup and reaching the selecting handler (`Result<R, GpuBackendFault>`); existing effect-boundary checks apply ([GPU-KERNEL-FAILURE](../specs/runtime/0034-GPUComputation.md#kernel-failures--gpu-kernel-failure), [`GapResolutionProofs.lean`](../research/error-model-evidence/GapResolutionProofs.lean)).
- [x] Thread-private first-fault words and early loop exits, with a 32-bit `atomic_min` dispatch word over chunks of at most `2^30 - 1` lanes.
- [x] Device `intDiv` records `DivideByZero` across integer widths.
- [x] Pass fault readback metadata from lowering.
- [ ] Lower kernel-local `try` and its safe-divisor path. Release the host map operation before propagating its abort.

## Workflow examples

- [ ] Run [EFFECTS-WORKFLOW](../specs/language/0017-AlgebraicEffects.md) examples in the corpus. Exercise `use`, value effects and typed failures. For timed workers, use a controlled clock and transport to verify [the workflow proofs](../research/error-model-evidence/WorkflowProofs.lean) and the [structured concurrency plan](algebraic-effects-and-structured-concurrency.md#structured-concurrency): scope drains children before resource release, cancellation abandons an undelivered permit, and only deadline expiry returns typed timeout. Gate HTTP on the [transport checks](../research/effects-and-error-handling-patterns.md#retry-and-time-resilience-retry).

## Docs and gate

- [ ] Port the book (`docs/book` chapters 2, 7, 8, 10, 11) and website docs and blog posts (`Error { message }`, `checkedMul`, `Arith` handlers) and delete their scope notes.
- [ ] Every program in [probes](../research/error-model-evidence/probes/) behaves as the specs say on `gc`, `arc` and `wasm32`, and the planned-IR and gap-model theorems hold on Osprey-emitted IR (`ir_lean`), ratcheting `proof-coverage-floor.json`.
- [ ] Run the full `/ci-prep` gate after every implementation item is in. All tests must pass.
