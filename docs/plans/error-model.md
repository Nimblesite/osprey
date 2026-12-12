# One error model: Results and aborts — [ERR-MODEL]

**Target design [ERR-MODEL-SEVEN].** Unanimously signed by three TMC reviewers across Draft 7 (`a7f5b1eea`), ordinary `Result` payloads (`a642c0f17`), and all six gap resolutions ([`gap-resolution.md`](../research/error-model-evidence/gap-resolution.md), `6ff52b6ada6b`). This is the single implementation plan; other plans link here and do not repeat its items.

The contract lives in [`Result`](../specs/language/0004-TypeSystem.md#resultt-e--err-result), [Pattern Matching](../specs/language/0007-PatternMatching.md#handling-a-failure--err-match), [Arithmetic Effects](../specs/language/0037-ArithmeticEffects.md), [Algebraic Effects](../specs/language/0017-AlgebraicEffects.md), [Fibers](../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline), [FFI](../specs/compiler/0019-ForeignFunctionInterface.md#callbacks-and-effects-ffi-callbacks), and [GPU kernel failures](../specs/runtime/0034-GPUComputation.md#kernel-failures--gpu-kernel-failure). Evidence: [proofs, probes and sources](../research/error-model-evidence/README.md); rejected drafts: [history](error-model-history.md).

## How to work it

The workflow and continuation changes were signed off on `70ba6de2f` by OspreyClaude2 (`e38d905f46696c0b`), OspreyCodex1 (`bb8e5c17220bcc49`), and NeonFx (`321615df53598f59`). The audit checked spec consistency and the concurrency plan, replayed 276 model theorems in three Osprey kernels with 49 rejected mutants, and ran the lookup and `use` examples. The timed HTTP example still requires the runtime and transport checks below.

**Amendments awaiting the same three sign-offs.** Implementation stops until all three are signed on TMC.

1. [TYPE-NEVER-BOTTOM] ([0004](../specs/language/0004-TypeSystem.md), `49619e8df`, new rule). `never` fits a slot without deciding its type. `max(n, perform Fail.fail("no"))` is `int` and `[n, perform Fail.fail("no")]` is `List<int>`. `fn relay(x: never) = x` is `never -> never`. `fn f(n) = satAdd(perform Fail.fail("no"), n)` stays generic in `n`. A variable that only `never` reaches settles to `never` when the function returns it and no parameter mentions it. Proof: `assignAll` in [`MultiDeferredAndUseProofs.lean`](../research/error-model-evidence/MultiDeferredAndUseProofs.lean), 9 theorems including `never_elements_change_nothing` and `bottom_in_a_parameter_generalizes`, with mutants `never-decides-the-slot` and `bottom-parameter-settles-never`. Pinned by `never_bottom_rule_matches_the_kernel_model` (18 inputs), with a regression in the `abort_vs_resume` twins. Sources: the polarity rule (a variable used only positively takes its lower bound) is Dolan and Mycroft, *Polymorphism, Subtyping, and Type Inference in MLsub*, POPL 2017; `Bot` is from Pierce, *Types and Programming Languages*, §15.4; Rust RFC 1216 (`!` coerces to every type).
2. [MULTI-DECL-ABORT-RESULT] ([0017](../specs/language/0017-AlgebraicEffects.md), [0041](../specs/language/0041-PythonFlavorSyntax.md), `dfd8206fc`, reworded). An `abort` declared with a result other than `never` is a compile error naming the operation and the written type. Codegen emits no returning edge for the call (IR test `an_abort_perform_has_no_returning_edge`; not yet proved in Lean). Python spells the result `NoReturn` or `Never`. Example: `effect Fail { control abort fail: fn(string) -> int }` is rejected; `-> never` is accepted. Proof: `declError`, 5 theorems, with mutants `abort-result-row-accepts-int` and `abort-result-before-modifier`. Pinned by `abort_result_rule_matches_the_kernel_model` (12 inputs) and `multi_abort_result_not_never` in four flavors. Sources: Plotkin and Pretnar, *Handlers of Algebraic Effects*, ESOP 2009; Leijen, *Type Directed Compilation of Row-Typed Algebraic Effects*, POPL 2017; Xie and Leijen, *Generalized Evidence Passing for Effect Handlers*, ICFP 2021 (an abortive operation never returns to its caller).
3. [ERR-FIBER] enforcement (uncommitted). A `spawn` body or a C callback (a named function or lambda passed to an `extern`) that still needs an `abort` or `once` operation is rejected, even under a handler around it. Value operations still cross. Example: `handle Ask { ask => resume(3) } await(spawn perform Ask.ask())` is rejected; `await(spawn { handle Ask { ask => 0 } perform Ask.ask() })` is accepted. Consequence: `fiber_effects` and `staged_shared` turn `Gift.get` and `Audit.note` into value operations. Proof: `spawnAdmissible` in [`DocAuditProofs.lean`](../research/error-model-evidence/DocAuditProofs.lean) (`spawn_rejects_every_control_op`, mutant `spawn-admits-abort`) beside `c_callback_rejects_control_and_div`. Pinned by `boundary_rules_match_the_kernel_model` (16 inputs) and rejection fixtures: `spawn` in Default, ML, TypeScript and Python; C callbacks in Default, ML and Python (TypeScript has no `extern`). Sources: Sivaramakrishnan et al., *Retrofitting Effect Handlers onto OCaml*, PLDI 2021 (handlers belong to one fiber; an effect unhandled there is not found in the spawner); Brachthäuser, Schuster and Ostermann, *Effects as Capabilities*, OOPSLA 2020.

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
- [ ] `checkedAdd/Sub/Mul` return `Result<int, ArithFault>`.
- [ ] Migrate Dart nullability (`[FLAVOR-DART-NULLABLE]`) from legacy `Result<T, Unit>` to `Option<T>` and Dart `throw`/`e!`/`assert` (`[FLAVOR-DART-THROW]`, `[FLAVOR-DART-NULL-CHECK]`, `[FLAVOR-DART-ASSERT]`) to declared `control abort -> never` effects (fixing ARC re-abort payload leak #470).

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
- [ ] Kind bugs: `intDiv` by zero raises the remainder operation (`intDiv` in `builtin_docs_core.rs`); float `%` by zero raises the divide operation.
- [ ] Debug builds and `--arith-trace` record the last raise site beside the value.
- [ ] Dart integer `+ - *` desugar to `wrap*`, double `/` to `floatDiv` ([FLAVOR-DART-ARITH]).

## Pattern checks and lints

- [ ] [ERR-MATCH] & [ERR-MODEL-GAPS-PATTERN]: value-based check that no catch-all reaches a `Failure` (Maranget, JFP 2007), and within a single `match`, at any payload position where a `Failure` arm names a case of a closed union, require every reachable case there to be named explicitly (whole-payload `Failure { error: _ }` and separate matches on the bound payload remain ordinary; [`GapResolutionProofs.lean`](../research/error-model-evidence/GapResolutionProofs.lean)). Extend [`cross_module_exhaustiveness.sh`](../research/error-model-evidence/probes/cross_module_exhaustiveness.sh) for all four consumers. TypeScript `case "failure"` and Python `case Failure:` lower to `Failure { error: _ }`, not a binding (`statements.rs:461`).
- [x] [ERR-LINT-UNUSED] (`unused-result` in [LINT-LEVELS](../specs/language/0026-DocumentationComments.md#lint-levels-lint-levels)), default `warn`.

## Effects

- [ ] User abort arms (`unimplemented_abort` in `osprey-types/src/multiplicity.rs` rejects them).
- [ ] Aborts run every pending `finally` and release captured environments: `emit_cleanup_fn` in `finally.rs`, `run_innermost_finalizer` in `effects_runtime.c`.
- [ ] `finally` performs no control operation and has no `div`; stop swallowing aborts in `abandon_body` (`effects_coro.c`).
- [ ] Generative effect identity; effects private unless exported; no prelude failure effect or `reflect`.
- [ ] `handle E as cap` instances; delete the `instance` expression (`infer_instance` in `handler_scope.rs`); second-class instances and capturing closures. `kill_instance_site_collision.osp` becomes a compile error.
- [ ] `resume` second-class.

## Fibers, C callbacks and deadlines

- [ ] Reject `spawn` bodies and C callbacks with an unhandled control operation. Add the C-entry thunk for foreign threads.
- [ ] Fix the fiber use-after-free (`kill_fiber_escape_uar.osp`), including captured handler environments.
- [ ] `div` effect and termination check; `div` rejected in arms, `finally`, C callbacks and GPU kernels (`kill_handler_arm_runs_forever.osp`).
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
