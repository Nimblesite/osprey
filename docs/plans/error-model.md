# One error model: Results and aborts — [ERR-MODEL]

Status: **Draft 7 [ERR-MODEL-SEVEN], unanimous reviewer ACCEPT at `a7f5b1eea`. Not implemented.**

The contract is the specs: [Error Handling](../specs/language/0013-ErrorHandling.md), [Arithmetic Effects](../specs/language/0037-ArithmeticEffects.md), [Algebraic Effects](../specs/language/0017-AlgebraicEffects.md) (identity, instances, `finally`, multishot) and [Fibers](../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline) (`div`, deadlines). Evidence: [index](../research/error-model-evidence/README.md) · [proof dossier](../research/error-model-evidence/PROOF-DOSSIER.md) · [examples](../research/error-model-evidence/examples.md) · [sources](../research/error-model-evidence/citations.md). The full Draft 7 rationale is `git show 2b2e956cb:docs/plans/error-model.md`; the review record is [error-model-history.md](error-model-history.md).

Each item lands test first: a failing test, then the fix, then an Osprey-kernel proof of the emitted IR where one can reach it ([PROOF-COVERAGE-IR]).

## Results and error types

- [ ] `Result` constructors become `Success { value }` / `Failure { error }` in the compiler, prelude, every flavor, tests and examples; `Error { message }` is deleted.
- [ ] `error type` declaration flag in every flavor; `E` of every `Result` must be an error type or a type variable.
- [ ] Each fallible built-in family gets a declared error type in place of `string` ([BUILTIN] intro in 0012); `checkedAdd/Sub/Mul` return `Result<int, ArithFault>`.
- [ ] [ERR-MATCH]: value-based catch-all check (usefulness per taken-apart position, Maranget JFP 2007) for `Failure` and for error-type cases. TypeScript `case "failure"` and Python `case Failure:` lower to `Failure { error: _ }`, not a binding (`statements.rs:461`).
- [ ] `?:` desugars to `Failure { error: _ }` (`desugar.rs:116-120`); add `orDefault`, `discardError`, `mapError`, `orFail`; delete `toOption`.
- [ ] [ERR-LINT-UNUSED], default `warn`.

## `try` and the sealed `Arith`

- [ ] `try` keyword: precedence above `?:`, below every other binary operator; block form; desugared to the handler with no AST node. Diagnostic for `try a + b == Success { … }`. `attempt(…)` in Python, TypeScript and Dart.
- [ ] `never` bottom type; abort operations return it.
- [ ] `Arith` becomes a sealed abort with `ArithFault { kind }`; delete value-mode `Arith`, `handle Arith`, policies, `exactArithmetic`, `wrappingArithmetic` and every policy in examples and tests.
- [ ] Kind bugs: `intDiv` by zero raises the remainder operation (`builtin_docs_core.rs:76`); float `%` by zero raises the divide operation.
- [ ] Debug builds and `--arith-trace` record the last raise site beside the value.
- [ ] Dart integer `+ - *` desugar to `wrap*`, double `/` to `floatDiv` ([FLAVOR-DART-ARITH]).

## Effects

- [ ] User abort arms (`multiplicity.rs:107` rejects them).
- [ ] Aborts run every pending `finally` and release captured environments: `finally.rs:54-58`, `effects_runtime.c:395-399`, `helpers.rs:65-69`.
- [ ] `finally` performs no control operation and has no `div`; stop swallowing aborts in `__manyFinally` (`helpers.rs:182`) and `abandon_body` (`effects_coro.c:275`).
- [ ] Generative effect identity; effects private unless exported; no prelude failure effect or `reflect`.
- [ ] `handle E as cap` instances; delete the `instance` expression (`handler_scope.rs:123`); second-class instances and capturing closures. `kill_instance_site_collision.osp` becomes a compile error.
- [ ] `resume` second-class.

## Multishot

- [ ] Fallible arithmetic legal in a `many` region (`probe_many_arith_outer.osp`).
- [ ] Abort handlers reinstalled per resumption with fresh instances (`sequence.rs:281`, `helpers.rs:97`, `escape.rs:440`).
- [ ] Reject a `many` request spanning a `finally` region (`probe_many_finally_twice.osp`).

## Fibers, C callbacks and deadlines

- [ ] Reject `spawn` bodies and C callbacks with an unhandled abort, `once` or `many`; C-entry thunk for foreign threads.
- [ ] Fix the fiber use-after-free (`kill_fiber_escape_uar.osp`), including captured handler environments.
- [ ] `div` effect and termination check; `div` rejected in arms, `finally`, C callbacks and GPU kernels (`kill_handler_arm_runs_forever.osp`).
- [ ] `spawn(deadline: d)`, `spawnDaemon(token)`, `DeadlineExceeded`, back-edge and call polls, expiry-wins commit, deadline-aware blocking primitives; delete `within`.
- [ ] Runtime service bound `Q` per step, so the elapsed-time theorem in `FiberDeadlineService.lean` applies.
- [ ] IR-to-Lean proof of the emitted poll (today only [planned IR](../research/error-model-evidence/compare/PlannedChecks.lean)).

## GPU

- [ ] Combinators handle their kernel's `Arith` and return `Result`, same on host and device; lowest failing index wins.
- [ ] Thread-private first-fault words, early return with safe divisor `1`, loop exit, 32-bit `atomic_min` dispatch word, chunks of `2^30 - 1` lanes.
- [ ] Bugs: overwriting `osprey_fault` (`gpu_device_lib.metal:12-15`); `osprey_div` records the remainder fault (`:60`); missing `lane_fault` breaks in `gpuFilter/Fold/Scan` (`gpu_device/entries.rs:46,151-163`); `strstr(source, "fault")` (`gpu_runtime.c:231-240`); host loop aborts past `operation.finish` (`gpu.rs:247`).

## Gate

- [ ] Every program in [probes](../research/error-model-evidence/probes/) behaves as the specs say on `gc`, `arc` and `wasm32`, and the planned-IR theorems hold on emitted IR.
