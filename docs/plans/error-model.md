# One error model: Results and aborts — [ERR-MODEL]

**Target design [ERR-MODEL-SEVEN].** Unanimously signed by three TMC reviewers across Draft 7 (`a7f5b1eea`), ordinary `Result` payloads (`a642c0f17`), and all six gap resolutions ([`gap-resolution.md`](../research/error-model-evidence/gap-resolution.md), `6ff52b6ada6b`). This is the single implementation plan; other plans link here and do not repeat its items.

The contract lives in [`Result`](../specs/language/0004-TypeSystem.md#resultt-e--err-result), [Pattern Matching](../specs/language/0007-PatternMatching.md#handling-a-failure--err-match), [Arithmetic Effects](../specs/language/0037-ArithmeticEffects.md), [Algebraic Effects](../specs/language/0017-AlgebraicEffects.md), [Fibers](../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline), [FFI](../specs/compiler/0019-ForeignFunctionInterface.md#callbacks-and-effects-ffi-callbacks), and [GPU kernel failures](../specs/runtime/0034-GPUComputation.md#kernel-failures--gpu-kernel-failure). Evidence: [proofs, probes and sources](../research/error-model-evidence/README.md); rejected drafts: [history](error-model-history.md).

## How to work it

The workflow and continuation changes were signed off on `70ba6de2f` by OspreyClaude2 (`e38d905f46696c0b`), OspreyCodex1 (`bb8e5c17220bcc49`), and NeonFx (`321615df53598f59`). The audit checked spec consistency and the concurrency plan, replayed 276 model theorems in three Osprey kernels with 49 rejected mutants, and ran the lookup and `use` examples. The timed HTTP example still requires the runtime and transport checks below.

**Amendments signed.** All three reviewers accepted `6843827dd` (spec tree `c2fccc59232c`) on TMC: OspreyCodex1 (`e7084e21fc195db5`), OspreyClaude2 (`e1f8418cb597f67e`) and NeonFx (`c1334c9ebd497028`). The audit replayed 325 model theorems on GC, ARC and Wasm, with 63 rejected mutants, checked the scholarly sources and ran the exact `never` and abort examples on GC and ARC. Running those examples under ownership and Wasm remains part of abort lowering.

- Each item lands test first: a failing test, then the fix, then an Osprey-kernel proof of the emitted IR where one reaches it ([PROOF-COVERAGE-IR]). Tick the box in the same commit.
- Start implementation after all three TMC reviewers accept the same spec revision. Claim a section on TMC and start it when its listed dependencies are complete.
- OspreyCodex1 (`ae42e84cfe85f8cd`), NeonFx (`79896771ee16a1b7`) and OspreyClaude2 (`bb8a06f963249bec`) accepted plan `3de99c4ae` against spec tree `c2fccc59232c`. The structural recursion proof is in `e2d3c07b8` and its checked example in `4c3881a16`. Any change to a signed rule requires an audited proof, checked examples and unanimous approval before implementation.

| Order | Section | Needs | Lead |
| --- | --- | --- | --- |
| 1 | [Continuation surface](#continuation-surface) | — | OspreyCodex1 |
| 1 | [Results](#results) | — | NeonFx |
| 2 | [Abort lowering](#abort-lowering) | Results | NeonFx |
| 3 | [`try` and the sealed `Arith`](#try-and-the-sealed-arith) | Abort lowering | NeonFx |
| 3 | [Pattern checks and lints](#pattern-checks-and-lints) | Results | OspreyCodex1 |
| 3 | [GPU](#gpu) | Abort lowering | OspreyCodex1 |
| 4 | [Effects](#effects) | Abort lowering | OspreyClaude2 |
| 5 | [Fibers, C callbacks and deadlines](#fibers-c-callbacks-and-deadlines) | Effects | OspreyClaude2 (rows and daemon), OspreyCodex1 (runtime and proofs) |
| 6 | [Workflow examples](#workflow-examples) | Results, `try`, Effects, Fibers, structured concurrency | OspreyCodex1 |
| 7 | [Docs and gate](#docs-and-gate) | all | OspreyCodex1 |

## Continuation surface

- [x] [MULTI-DEFERRED]: reject multishot declarations in compiler and editor checks across the flavors. Replace active multishot examples and CI requirements with rejection coverage, and verify bare `control` and `control abort`.

## Results

- [x] `Result` constructors are `Success { value }` and `Failure { error }` across the compiler, prelude, flavors, tests and examples.
- [x] `?:` matches `Failure { error: _ }`; the prelude supplies `orDefault`, `discardError` and `mapError` ([BLOCK-USE-RESULT]).
- [x] `Option<T>` is the prelude type. Python flavor's `None` becomes `Option<T>.None` ([FLAVOR-PYTHON-FUNCTIONS]), and `input()` returns `Option<string>`.
- [x] `checkedAdd/Sub/Mul` return `Result<int, ArithFault>`.
- [x] Migrate Dart nullability (`[FLAVOR-DART-NULLABLE]`) from legacy `Result<T, Unit>` to `Option<T>` and Dart `throw`/`e!`/`assert` (`[FLAVOR-DART-THROW]`, `[FLAVOR-DART-NULL-CHECK]`, `[FLAVOR-DART-ASSERT]`) to declared `control abort -> never` effects (fixing ARC re-abort payload leak #470). Done: 9650c7e5d (throw), 1f93a02aa2 (Option).
- Dart is a non-goal for this branch (user decision): no new Dart work lands here, and the existing Dart failure `stateless_widget_subclass_builds_under_gc_and_arc` is tracked outside this plan.

## Abort lowering

- [x] `never` bottom type at assignments and branch joins ([proofs](../research/error-model-evidence/SpecConsistencyProofs.lean)).
- [x] Abort operations return `never` and lower without a returning edge.
- [ ] `try` lowers to the operand's operations with one local exit per fault and no handler frame or coroutine ([`PlannedChecks.lean`](../research/error-model-evidence/compare/PlannedChecks.lean)). Finish `local_try.rs`, ARC slot cleanup and reachability through `Spawn.deadline`, `return_clause` and `finally`. Verify the try microbenchmark and restore all 24 ownership benchmark builds and goldens from v0.39.2. Pi10 reported 0/24 ownership builds on `ca62085ce`.
- [ ] User aborts compile by evidence passing (Xie and Leijen, ICFP 2021), not `_setjmp` ([`bench_memory_modes.c`](../research/error-model-evidence/bench_memory_modes.c)): native `ctx*` with uniform `(ctx, env, args)` closures and C-entry thunk `(env, args)`, wasm32 global slot, and GC-scanned / ARC drop-fn / ownership single-move abort records; every exit releases its captured environments.
- [ ] [MULTI-COST-ABORT] Recover ARC and GC performance (NeonFx). Pi10 reported ARC slowdowns against v0.39.2 (#524): wordfreq 4.66×, textstats 3.31×, mergesort 2.82×, quicksort 2.66×, digitsum 2.36× and binarytrees 2.24×. Integrate #524 under the signed rules and use equivalent workloads, build flags and allocators. Elide frames only where no nonlocal exit crosses live owned slots, including through indirect calls. Prove frame balance and release, keep unwind assertions, bring all six ARC workloads within 5% of baseline, and verify no spurious GC owner frames. Measure `checkedAdd` separately for allocation and throughput regressions.
- [ ] Remove runtime abort and exit paths, including the WASI libc `abort` import ([FAILURE-EXPLICIT]). Agree the typed paths for allocation refusal, stack exhaustion and entropy failure before changing those interfaces. Reuse the refusal and recursion fixtures in the [runtime hardening plan](memory-safety-and-compile-time-ownership.md#runtime-hardening).
- [x] An unbounded wasm32 dead wait reports once and diverges.

## `try` and the sealed `Arith`

- [ ] `try` keyword: precedence above `?:`, below every other binary operator; block form; desugared to the handler with no AST node. Diagnostic for `try a + b == Success { … }`. `attempt(…)` in Python and TypeScript with uniform issue+remedy diagnostics.
- [ ] `try { body } finally { cleanup }` (Default) and indented `try` / `finally` blocks (ML) desugar to the sealed `Arith` handler with its `finally` clause ([ERR-MODEL-GAPS-FINALLY], [`TryFinallyProofs.lean`](../research/error-model-evidence/TryFinallyProofs.lean), [`GapResolutionProofs.lean`](../research/error-model-evidence/GapResolutionProofs.lean)): verify parse against neighboring forms, run `withConnection` exact-once release on return, `Arith` fault and another abort across GC, ARC and ownership, and prove emitted cleanup on each applicable backend.
- [ ] `Arith` becomes a sealed abort with `ArithFault { kind }`; delete value-mode `Arith`, `handle Arith`, policies, `exactArithmetic`, `wrappingArithmetic` and every policy in examples and tests.
- [ ] Verify zero divisors produce `DivideByZero` for `intDiv` and `RemainderByZero` for floating-point `%`. In `EmittedSafetyChecks.lean`, prove the exact kind for each case, including overflow.
- [ ] Debug builds and `--arith-trace` record the last raise site beside the value.
- [x] Dart integer `+ - *` desugar to `wrap*`, double `/` to `floatDiv` ([FLAVOR-DART-ARITH]).

## Pattern checks and lints

- [ ] [ERR-MATCH] & [ERR-MODEL-GAPS-PATTERN]: Require explicit coverage of each reachable failure where an arm names a Result constructor. Apply the same rule to named cases of a closed union inside a Failure payload. A wildcard-only match leaves this requirement inactive. Commit the activation proofs and whole-Result forwarding example, then wire `cross_module_exhaustiveness.sh` into CI with nested sibling-wildcard coverage in the four in-scope flavors, including TypeScript.
- [ ] [ERR-LINT-UNUSED] `762111597` covers file and function scope, exports, explicit `_` discards, lint levels and LSP ranges. Six lint theorems replayed on GC, ARC and Wasm. Verify and fix unflattened private module bindings through the single-file CLI and editor, and refresh the stale discarded-values fixture comment. The focused LSP cases passed. OspreyClaude2 resolves the `bank::table` effect-row failure in the full diagnostics subset.

## Effects

- [x] User abort arms (`unimplemented_abort` in `osprey-types/src/multiplicity.rs` rejects them).
- [x] Aborts run every pending `finally` and release captured environments: `emit_cleanup_fn` in `finally.rs`, `run_innermost_finalizer` in `effects_runtime.c`. Done: a control-free `finally` always reaches its env release; 6320f3a16 fixed the double free when an outer arm drops a resumed continuation (`dropping_a_continuation_an_inner_arm_resumed_unwinds_every_activation_once`, GC and ARC, 0 live).
- [ ] [EFFECTS-FINALLY-TOTAL] Verify that `finally` rejects unhandled control and `div`, including through calls. Preserve an abort through `abandon_body` in `effects_coro.c`.
- [x] Generative effect identity; effects private unless exported; no prelude failure effect or `reflect`. Done: `effect_identity_is_its_declaration.ospo`, `private_effect_cannot_be_handled_outside_its_module_and_reports_once` (46489dde9); the prelude declares only the value effect `Signal` and the sealed `Arith`.
- [ ] [EFFECTS-INSTANCE] Keep the `handle E as cap` desugaring and rejection of standalone `instance E`. Scope carriers to lexical bindings and reject storing them by declaration or assignment, including in handler arms. Check shadowing, returns, spawn, channel send and C callbacks. Report the escape site and the source name of the capability.
- [x] Capability parameters `cap: instance E`, keyed by the declaration, so the spec's `parseWith(cap, raw)` compiles [EFFECTS-INSTANCE]. Done: both flavors (`passedDown`, `passedPastDefault` in `finalizers_masks_instances.test`); parameters are second-class too (`capability_is_second_class.ospo`).
- [x] `resume` second-class. Done: no value form (parse error), lambda capture and `spawn resume(x)` rejected (5b8c7d5db, `resume_in_arm_lambda.ospo`).

## Fibers, C callbacks and deadlines

- [ ] [ERR-FIBER] Reject unhandled control in `spawn` bodies and C callbacks. Check every form lowered to a C pointer, including resolved aliases, local lambdas and forwarded extern parameters. Cover declared externs and builtin callback slots such as `spawnProcess` and `httpListen`. Verify source ranges in the CLI and LSP. The C-entry thunk for foreign threads ships with evidence passing.
- [x] Fix the fiber use-after-free (`kill_fiber_escape_uar.osp`), including captured handler environments. Done: spawn snapshots retain inherited handler environments (693d82c6e); end to end, `a spawned fiber outlives the handler it inherited` in `finalizers_masks_instances.test` (both flavors, GC and ARC, fails without the retain).
- [x] [ERR-DEADLINE] Prove direct recursion total only when every self-call shrinks the same parameter by a strict pattern subterm. Keep lexical provenance through immutable aliases. Inspect guard calls and reject unresolved recursion in handlers or `select`. A list rest is smaller only after consuming an element. Prove the fixed-parameter rule and test alternating parameters, empty prefixes, guards and hidden calls. Reject `div` in arms, `finally`, C callbacks and GPU kernels. Status (OspreyClaude2): proofs `e2d3c07b8`; `termination.rs` seeds `div` on unproved recursion before solving, keeps or-patterns only when every alternative binds strictly and never tracks `mut` aliases (AST test `only_names_strict_in_every_alternative_are_parts`). Both flavors of `div_rejected_in_arms_finally_callbacks.ospo` reject `spin`, `countdown`, `again`, `ping`, `hidden`, `walk`, `chase`, `loosen`, `drift` and accept `size`, `pairs`, `climb`, `fall`, `flipped`.
- [x] Preserve the recursive GPU row-walk tests and goldens ([GPU-KERNEL-FORM]). Prove bounded integer recursion when every self-call steps the same integer parameter by one toward an unchanged bound (literal or unchanged parameter), dominated by strict `<` for increment or `>` for decrement. Reject equality-only guards and moving bounds. Keep `div` on floats and I/O retry loops. Evidence: `740b09747` (checked example and strictness), `fc0f2e30b` (signed widths and float counterexample). `153c14434` implements the guarded steps, GPU stop guards, retry rows and Talon bounds. Its builtin-name test also accepts a shadowing identity closure declared as `let wrapAdd = fn(a, _b) => a`. The emitted IR repeats the same argument. Resolve the actual builtin and assert that the shadowed call retains `div` (OspreyClaude2). Done: `b6ad18be2` resolves step names to the builtin only when no parameter, local or user function shadows them, keeps one witness (direction and bound) per slot so `bounce` stepping up and down is rejected, and resolves `M::f` self-calls by full path past shadowing locals; `div_rejected_in_arms_finally_callbacks` rejects `bounce`, `shadowed`, `shadowing` and `Knot::spin`, and accepts `Wrap::total` calling `Other::total`.
- [x] [ERR-MODEL-GAPS-EXTERN]: Default and ML `extern … ![]` and Python `@extern` with `@requires()` declare termination. Omission propagates `div` through callers. Verified the C ABI against the same declaration without the row ([`GapResolutionProofs.lean`](../research/error-model-evidence/GapResolutionProofs.lean)).
- [x] [ERR-MODEL-GAPS-CLOCK]: evaluate the timed-spawn budget once in the caller, store a saturated monotonic cutoff and return `Result<T, DeadlineExceeded>` through ordinary `await`.
- [ ] Poll `div` back edges and calls, wake blocking primitives on expiry, and commit before terminal cleanup with expiry winning ties. Runtime wait changes landed in `d2684d391` and `04dd3138a`. The generated thunk still evaluates user `finally` before committing. With a 10 ms cutoff, assert that a return at 9 ms survives 2 ms of cleanup and a return at 10 ms expires. A ready `select` arm currently mutates its channel when the cutoff passes while acquiring the lock. Recheck the cutoff under that lock before mutation. Lower the sealed deadline abort before `recv`, `await`, `send` or `select` can use an expired result. Verify cleanup, managed payloads and nested `try` with a controlled clock on macOS, Linux, Windows UCRT and Wasm.
- [ ] [ERR-MODEL-GAPS-DAEMON]: only optional `main(daemon: DaemonToken)` receives the opaque token for `spawnDaemon(token) e`; its `await` answers `T`. Delete `within`.
- [ ] Prove the active single-resume deadline path in `FiberDeadline.lean` and its runtime service bound `Q` in `FiberDeadlineService.lean`. Audit the existing copy model and keep its proof identities while isolating cloning as future design.
- [ ] IR-to-Lean proof of the emitted deadline conversion, poll and commit ordering (today only [planned IR](../research/error-model-evidence/compare/PlannedChecks.lean)).

## GPU

- [ ] [ERR-MODEL-GAPS-GPU]: combinators handle kernel `Arith` and return `Result<_, ArithFault> ! GpuBackend` with the same lowest-index `ArithFault` kind on host and device. The in-flight Default and ML tests assert both fault orders, exact `Success(Failure(...))` under outer `try`, and operand-preserving local recovery under inner `try`. They still require typed fault results in place of legacy fault strings.
- [ ] `effect GpuBackend { control abort fail: fn(GpuBackendFault) -> never }`: forced-backend decline, init, compile, allocation/OOM, dispatch and readback failures abort through `GpuBackend.fail` with no host retry, crossing `try` untouched, running cleanup and reaching the selecting handler (`Result<R, GpuBackendFault>`). Reject a negative signed lane count before converting or dispatching and assert zero device dispatches on that path ([GPU-KERNEL-FAILURE](../specs/runtime/0034-GPUComputation.md#kernel-failures--gpu-kernel-failure), [`GapResolutionProofs.lean`](../research/error-model-evidence/GapResolutionProofs.lean)).
- [x] Thread-private first-fault words and early loop exits, with a 32-bit `atomic_min` dispatch word over chunks of at most `2^30 - 1` lanes.
- [x] Device `intDiv` records `DivideByZero` across integer widths.
- [x] Pass fault readback metadata from lowering.
- [ ] Lower kernel-local `try` and its safe-divisor path. Release the host map operation before propagating its abort.

## Workflow examples

- [ ] Run [EFFECTS-WORKFLOW](../specs/language/0017-AlgebraicEffects.md) examples in the corpus. Exercise `use`, value effects and typed failures. For timed workers, use a controlled clock and transport to verify [the workflow proofs](../research/error-model-evidence/WorkflowProofs.lean) and the [structured concurrency plan](algebraic-effects-and-structured-concurrency.md#structured-concurrency): scope drains children before resource release, cancellation abandons an undelivered permit, and only deadline expiry returns typed timeout. Gate HTTP on the [transport checks](../research/effects-and-error-handling-patterns.md#retry-and-time-resilience-retry).

## Docs and gate

- [ ] Port the book (`docs/book` chapters 2, 7, 8, 10, 11) and website docs and blog posts (`Error { message }`, `checkedMul`, `Arith` handlers) and delete their scope notes.
- [ ] Validate new `ir_lean` instruction and runtime semantics before counting their proofs. Treat raw `srem MIN, -1` as undefined and invalid shift counts as poison; reject `isExact` on `sdiv`, `lshr` and `ashr`; refuse undeclared `global_name` in `addressof`. Interpret signed/unsigned operands, `zext`/`sext`, `evalOvf` and `compare` at the declared bit width; invalidate two-sided overlapping `storeAt` cells using `[IR-LEAN-FORCE]` `Nat.ble`/`Nat.blt` (preserving fast kernel replay). Track ownership frame identity, live slots and LIFO push/pop balance across function returns. Split `Exec.lean` below 500 LOC (`Runtime.lean`) and gate on `LlvmSubset/Soundness.lean` plus guard/pop mutations. Status (NeonFx, uncommitted WIP): `Memory.lean`, `Force.lean`, `Runtime.lean`, `Exec.lean`, `Ledger.lean`, `Soundness.lean`, `Syntax.lean`, `ir_lean` `ops.py`/`emit.py`/`tests/main.py` built cleanly (`lake build LlvmSubset` 13/13); two-sided `storeAt` + `Nat.ble`/`Nat.blt` speed fix queued on unfreeze. [LLVM Language Reference](https://llvm.org/docs/LangRef.html)
- [ ] Validate list calls against the runtime before proving their callers: immortal empty singleton, managed-element ownership on push, builder consumed on seal, retained alias for nonpositive drop, and views that depend on their source's lifetime. Reject unsupported cases and test mutations that reuse a sealed builder or release the source before a view read.
- [ ] Every program in [probes](../research/error-model-evidence/probes/) behaves as specified on `gc`, `arc` and `wasm32`. Prove at least 10.00% of actual compiler-emitted IR with `ir_lean` and the Osprey kernel before release. Ratchet `proof-coverage-floor.json` from the gate's counts and exact proof set. Record translator limitations with the affected item.
- [ ] Review the mixed corpus commits `4564e268e` and `04dd3138a`. The in-flight restoration of `outerRecovery` and `policySweep` assertions passes 15 Default arithmetic tests. Verify ML parity and sized-integer `counting`, keep the goldens and share one exact fault-kind helper in the test prelude. Bring `effects_runtime.c` and `gpu_device_lib.metal` within the file limit and verify deslop headroom.
- [ ] Exercise multishot rejection, explicit Failure matching, capability escape, forbidden boundary effects and sealed Arith through the LSP in each flavor that supports the corresponding surface. Check diagnostic severity, span and remedy.
- [ ] Validate the Native migration with a compiler artifact pinned to an exact commit. VSIX bundling reproduced legacy `Arith`, callback-row and `Failure` collision errors. The digest-verified Native v0.10.9 launcher still emits the same slice callback as pinned v0.7.1. The compiler rejects that declaration in a handler and accepts the isolated probe with `![]`. Verify host totality before migrating the launcher. The `@osprey/json` fix `3e755417b` passed its package gate on v0.39.2 and the candidate and awaits main-first publication. Publish the migrated Native dependencies, workbench and launcher, verify their digests, build the VSIX and run the installed-VSIX workbench tests ([EDITOR-VSIX-WORKBENCH]).
- [ ] CI runs the error-model proofs, their mutants and rule coverage (OspreyClaude2). `ca06f6d8c` wires `make _check_error_model_proofs` into the Lean speed gate. Require the step in `ci-proof-contract-tests.mjs` and the local CI gate, build the exporter on a clean checkout, and treat Lean warnings as errors. Reconcile the replay set with every theorem in the rule table and check mutant rejection reasons.
- [ ] Speed proof replay. Profile emitted overflow proofs separately from exporter, Wasm startup and mutant compilation. Prove any faster integer reduction equivalent at all admitted widths before counting it. Reuse checker startup across independent requests with fresh theorem environments and run mutants with bounded concurrency. Measure before and after on the same certificates, with identical theorem identities, axiom checks, backends and mutant rejection reasons.
- [x] Unsigned `abs` and `intDiv` never demand `Arith.overflow`: an unsigned `abs` is the identity and no unsigned divisor is `-1`, matching codegen (`55864acc9`, `narrow_minimums_are_not_proved_total` both flavors; Pi8 finding).
- [ ] A float literal divisor counts as nonzero only at its target width: `1.0e-10` is `0` in `float16` and `1.0e-46` in `float32`, so `nonzero_literal` in `osprey-types/src/arithmetic.rs` and `is_nonzero_float_literal` in `osprey-codegen/src/arithmetic.rs` must round to the operand's width before proving a division total (Pi8 finding; Arith owner NeonFx).
- [ ] Run the full `/ci-prep` gate after every implementation item is in. All tests must pass.
