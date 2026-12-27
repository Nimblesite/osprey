# Algebraic effects and structured concurrency

**Open issues:** [#402](https://github.com/Nimblesite/osprey/issues/402) effect-provenance error has no source position · [#346](https://github.com/Nimblesite/osprey/issues/346) GPU and staged-effects spec and coverage gaps · [#397](https://github.com/Nimblesite/osprey/issues/397) HTTP handlers take one global heap lock · [#469](https://github.com/Nimblesite/osprey/issues/469) streaming HTTP and `wss://` receive · [#461](https://github.com/Nimblesite/osprey/issues/461) UDP socket effect

Finish scoped row polymorphism, effect ownership, structured concurrency, and their debugger and editor views. The [error-model plan](error-model.md) owns failure and continuation changes.

Contracts: [Algebraic Effects](../../specs/language/0017-AlgebraicEffects.md) (including implicit effects and host operations), [compile-time effects](../../specs/language/0056-Metaprogramming.md#compile-time-effects-meta-effects), [Structured Concurrency](../../specs/language/0036-StructuredConcurrency.md), [Fibers](../../specs/language/0011-LightweightFibersAndConcurrency.md), [WebAssembly target](../../specs/compiler/0022-WebAssemblyTarget.md), [Language Server](../../specs/tooling/0020-LanguageServerAndEditors.md) and [Debugger](../../specs/tooling/0021-Debugger.md).

## Scoped row polymorphism

- [ ] Put latent effect rows into `Type::Fun` (`src/toolchain/crates/osprey-types/src/ty.rs` has no row field today) and quantify, unify and discharge scoped row tails independently (`osprey-types/src/effect_rows/{check,solver}.rs`): upper bounds, duplicate labels, exact operation and instance discharge, occurs checks, shared-tail unification (`<E|r> = <F|r>` has no finite solution; freshening must not discard the shared-tail constraint), callbacks returning callbacks, record fields, shadowing and separate compilation [EFFECTS-ROW-POLY], [EFFECTS-GENERIC-ROWS], [STAGE-POLY-PREREQ]. Check: new cases in `osprey-types/src/effect_rows_tests.rs` and `effect_rows_exports_tests.rs` pass, and one `!e` helper instantiates at distinct call sites with distinct rows; old inference cases are regression evidence only.
- [ ] Invocation-time specialization: an escaping callable or lazy iterator carrying a statically handled latent operation is discharged against its invocation handler, not its construction handler (`osprey-types/src/effect_rows/validate_handlers.rs`, where `validate_static_escape` fails closed today; `osprey-codegen/src/effects.rs`) [EFFECTS-STATIC-DISCHARGE], [STAGE-LOWER-ORDER]. Check: an escaped callable or lazy iterator under a static handler compiles with no effect dispatch in the emitted IR; cases in `osprey-cli/tests/staged_hygiene.rs`.

## Multicore [CONCURRENCY-MULTICORE]

Make fibers that share nothing run at full speed on every core. The contract and today's figures are in [CONCURRENCY-MULTICORE](../../specs/language/0011-LightweightFibersAndConcurrency.md#fibers-on-several-cores-concurrency-multicore), the memory design in [MEM-MULTICORE](../../specs/compiler/0018-MemoryManagement.md#values-on-several-cores-mem-multicore). Root: [#397](https://github.com/Nimblesite/osprey/issues/397).

It follows [in-place reuse](memory-safety-and-compile-time-ownership.md#in-place-reuse-mem-reuse) and shares its foundation: reuse asks whether a value has one owner, and this work makes that question free for a local value and one atomic read for a shared one. Reuse is written against a single "has one owner" operation, so only that operation changes here. An item is ticked when its cases pass in CI, never on one faster benchmark.

- [ ] **1. Count the waiting first.** Count heap lock acquisitions, waits for a handler turn and waits for an HTTP turn under `OSPREY_ARC_DEBUG=1`, with a corpus program for each row of the contract's second table: scalar work, record, union, list, map and string building, a value handed over, a value both sides hold, two handlers with separate state, two HTTP requests. CI compares the counts with a recorded file that only goes down. Times at 1, 2 and 4 fibers are reported, not gated. Check: a runtime with the global lock put back fails.
- [ ] **2. Local and shared values [MEM-MULTICORE].** Write the count rule in Lean, with its laws: a shared block never points at a local one, a block is freed once, and only its last holder frees it. Generate the runtime's C from it. Mark at `spawn`, `send`, `await`, handler state and every runtime thread that takes a value. Check: 0 lock acquisitions for each program whose fibers share nothing; the same programs and their shared twins under ThreadSanitizer and AddressSanitizer; an unmarked crossing fails.
- [ ] **3. Allocation without the lock.** A pool for each thread, a lock-free return list for blocks freed elsewhere, and a live-block registry that is read without a lock. The heap ceiling and the live count stay exact when threads exit. Check: one fiber allocates and another frees, for a million blocks, in constant memory. Then delete the lock from the ARC and ownership paths.
- [ ] **4. Reuse across fibers.** Run every row of [MEM-REUSE-SHAPES] inside fibers, on values made there, handed over and held by both sides. Check: the block counts equal the single-threaded ones for the first two, and the third copies and leaves the other side's value unchanged.
- [ ] **5. The tracing collector.** Pages for each thread, with allocation outside the lock between collections. Collection still stops every fiber. Check: as item 1, under `gc`.
- [ ] **6. Turns for each handler [SERIAL-TURN].** `effects_turn.h` keeps one turn for the whole process. Give each handler region its own, and share it where two regions share a captured cell. The flat-combining queue under [Structured concurrency](#structured-concurrency) replaces the wait inside a turn and comes after. Check: two regions with separate state never wait for each other; two that share a cell always take turns.
- [ ] **7. HTTP handlers in parallel [HTTP-SERVER-CONNECTIONS].** The compiler knows which `extern` functions a handler can reach. One that reaches none, or only those declared safe from two threads, runs without the server's turn; any other keeps it. Settle the declaration's spelling in [spec 0019](../../specs/compiler/0019-ForeignFunctionInterface.md) first. Then workers go from at most four to one per core. Check: requests a second rise with the cores for a handler with no `extern`, and a SQLite handler never has two calls inside at once.
- [ ] **8. More fibers than cores.** Each fiber costs a thread today. Measure 10,000 CPU-bound and 10,000 waiting fibers, then decide in spec 0011 between a limit on how many run at once and fibers that share threads. A blocked fiber must never use up a core's place. Check: the 10,000 finish, in bounded memory, about as fast as four fibers doing the same work.

## Continuation ownership and lifetime

The [ownership plan](memory-safety-and-compile-time-ownership.md#continuations-fibers-and-channels) owns the `ownership` restrictions.

- [ ] Pin finalizer order and zero live ARC objects when a suspended native continuation is cancelled or dropped [EFFECTS-FINALIZATION], [CANCEL-KILLSAFE].

## Structured concurrency

This work shares the unwinding above: `abandon_body()` in `src/toolchain/compiler/runtime/effects_coro.c` already runs handler finalizers inner to outer, and the fiber runtime's `select` primitive has a source-order deterministic tie-break. Constraints: structured concurrency (`scope`/`cancel`/`join`) starts on native and follows `wasm32`'s cooperative fiber contract ([CONCURRENCY-WASM], [WASM-TARGET-RUNTIME]); deterministic mode ([CONCURRENCY-DETERMINISTIC]) is sequential, so `cancel` before the victim's driving `await` still dequeues it and turn order is spawn order; staged effects keep captured-state ownership and alias evidence through discharge, and residual memory access still requires the same synchronization and exclusivity proof; cycles are rejected statically, with no Orleans-style runtime deadlock timeout.

- [ ] `scope` keyword and `scope_expression` in `src/toolchain/tree-sitter-osprey/grammar.js` and `src/toolchain/tree-sitter-osprey-ml/grammar.js`, lowered to one `Expr::Scope` (`osprey-syntax/src/default/expr.rs`, `osprey-syntax/src/ml/`, `osprey-ast/src/lib.rs`) [CANCEL-SCOPE]. Check: `cargo test -p osprey-syntax` parses `scope { ... }` to `Expr::Scope` in both flavors.
- [ ] Scope registry in `src/toolchain/compiler/runtime/fiber_runtime.c`: `spawn` attaches to the innermost scope, normal exit waits for children, scope exit reclaims its fiber and channel handle memory, and an implicit root scope wraps program entry [CANCEL-SCOPE]. Check: `run_test_corpus.sh gc` and `arc` reproduce every existing golden byte for byte.
- [ ] `cancel` and `join` keywords, `Expr::Cancel`/`Expr::Join`, and `Outcome<T>` with `join` and `cancel` builtins in `osprey-types/src/builtins.rs`; ordinary cancellation is observed at suspension points (`await`, `send`, `recv`, `sleep`, `yield`, control operations), declines to resume (drops the continuation and runs finalizers) and completes the fiber as cancelled (`fiber_runtime.c`, `effects_coro.c`) [CANCEL-REQUEST], [CANCEL-POINTS], [CANCEL-DELIVERY], [CANCEL-JOIN]. Check: a both-flavor suite in `src/osprey/tests/regressions/fiber/`.
- [ ] Exercise [CANCEL-JOIN] through program entry. Check the cancelled entry outcome, one-line spawn-site diagnostic and finalizer order. Reject a pattern that tries to match cancellation from `await`.
- [ ] `cancel` runs the existing handler finalizers innermost first through `abandon_body()`, with one-shot shielding so a further cancel cannot interrupt cleanup; `finally` clauses are total and perform no control or suspending operations ([EFFECTS-FINALLY-TOTAL], [CANCEL-FINALLY]; [`DocAuditProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/DocAuditProofs.lean) `admissible_finalizer_never_suspends`, `admissible_finalizer_is_total`). Check: cancelling a fiber suspended two handler regions deep records finalizer order and shielding.
- [ ] Channel wait-queue removal in `fiber_runtime.c`: cancelling a blocked sender or receiver removes it without consuming, duplicating or losing an element [CANCEL-KILLSAFE]. Check: a golden proves the element count is conserved under both corpus backends.
- [ ] Turn completion under performer cancellation: a turn whose arm is already running completes and its answer is discarded; a performer still queued is dequeued without the arm running [CANCEL-KILLSAFE]. Check: a both-flavor regression in `src/osprey/tests/regressions/fiber/`.
- [ ] Implement `race(a, b) -> T` over channel selection and test deterministic completion ties [CANCEL-DEADLINE]. The [error-model plan](error-model.md#fibers-c-callbacks-and-deadlines) owns timed spawn, `div`, polling and deadline cleanup.
- [ ] Turns: name the shipped `in_flight` serialization as turns and replace it with a flat-combining turn queue with a single-CAS fast path, after a `src/toolchain/benchmarks/cases/<name>/` microbenchmark compares it with the current round-trip serialization; deterministic mode keeps total turn order equal to the spawn order of performers [SERIAL-TURN], [SERIAL-CONTENTION].
- [ ] Turn graph over effect-row summaries in `osprey-types/src/effect_rows/`: reject waiting cycles between distinct owners with a named-cycle diagnostic [SERIAL-REENTRANCY]. Check: must-reject fixtures for a direct cycle and a cycle through a helper lambda.
- [ ] `reentrant` surface: a `reentrant` operation returns `Unit`, and performing it inside its own active turn enqueues a new turn [SERIAL-REENTRANCY]. Check: a must-reject fixture for a non-`Unit` `reentrant`.
- [ ] `atomic { ... }` and `retry`: grammar and `Expr` variants; multi-region turn acquisition in canonical order (optimistic logging later); row-checked isolation that rejects `spawn`, `await`, `send`, `recv`, `sleep` and outward operations inside the block [SERIAL-ATOMIC]. Check: must-reject fixtures for a suspending operation inside `atomic` and `retry` outside it, and a bounded-buffer blocking-condition test via `retry` in both flavors.
- [ ] Spec bookkeeping: move `0036-StructuredConcurrency.md` sections from "normative target" to shipped as each item lands, replace [CONCURRENCY-CANCEL-DESIGN] in `0011-LightweightFibersAndConcurrency.md` with the real semantics and keep [EFFECTS-FIBER-PERFORM] truthful. Check: `make ci` green.

## Targets, traces and editor

- [ ] Reproduce or close the review lead of 2026-11-06 (unconfirmed): static-handler monotonicity is not transitive, and invalid unused arms are erased before they are checked (`osprey-ast/src/stage.rs`, `lower_static.rs`). Check: a confirmed case becomes a GitHub bug with a failing test.
- [ ] Run the 63 resumable-effect corpus programs the macOS host target skips with "a suspended continuation cannot cross or outlive a synchronous host call" (`src/osprey/tests/effects/{multiplicity,resume,scope}`, `src/osprey/tests/modules/{ml_layout_depth,module_effects_rows,signature_ascription}.test.*`; `osprey-cli/src/target_capabilities.rs`). Check: they run on the macOS host and match their goldens.
- [ ] `once` continuations on wasm32 when the stack-switching backend provides them, with answers identical to native; until then the rejection names the operation (`osprey-cli/src/target_capabilities.rs`, `osprey-cli/tests/target_capabilities.rs`, `osprey-cli/tests/staged_multiplicity.rs` `ONCE_ON_WASM`) [MULTI-WASM], [STAGE-WASM]. Check the output against the native golden and verify capability rejections name the operation.
- [ ] Effect trace: a debug build and the DAP view record the resolved perform site, the actual runtime handler instance and the resumption branch, innermost first, excluding static-discharged sites (`osprey-debug`, debug codegen, the VS Code extension's DAP view) [MULTI-TRACE], [DEBUGGER-EFFECT-TRACE]. Check: a paused session shows the trace and selecting an entry navigates to the perform or arm.
- [ ] Pin LSP handler implementations and the hint to declare a handler static for value-only operations ([STAGE-HANDLE-STATIC], [`DocAuditProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/DocAuditProofs.lean) `control_once_never_suggested_static`).

## Local and implicit effects

Gated by stabilization mode: no step starts until the user lifts it. The contract: effects need no declaration when their use implies one, host operations can be substituted like any other effect, and a substitution can be aimed at one function; a build that substitutes nothing compiles to the same IR as today.

### Surface syntax

- [ ] Fix the spelling of a directed substitution (provisionally `handle static E within f { arms }`) in Default, ML and Python; each flavor parses it with its fixed grammar. Check: grammar tests in every flavor and `failscompilation/` programs for a missing target, a target that is not a function and `within` on a non-static handler where the plan decides that is refused.
- [ ] Name the builtin effects and their operations in one table of the effects spec, cited by the prelude [EFFECTS-HOST-OPS].

### Implicit effects [EFFECTS-IMPLICIT]

- [ ] Resolve an undeclared effect name to an implied effect owned by the performing module [EFFECTS-IMPLICIT-SCOPE]. Check: the spec's `Audit` example runs; rejected twins for a handler-only module, the same name implied in two modules and handled unqualified, and a module path that names no implied effect.
- [ ] Infer operation types by unification over performs and arms, generalised like top-level functions [EFFECTS-IMPLICIT-OPS]. Check: one corpus program implies an effect with three operations of different types used from two modules; rejected twins for an unconstrained operation type, an arm the interface lacks (with the suggestion in the expected diagnostic) and a conflicting perform type; a warning test for an operation no perform uses.
- [ ] Mode limits [EFFECTS-IMPLICIT-MODE]. Check: `handle static` on an implied effect discharges with zero residue; rejected twins for `resume` in an implied operation's arm and for a generic use.
- [ ] Equivalence gate [EFFECTS-IMPLICIT-SAME]. Check: CI inserts the implied declaration into every corpus program with an implicit effect and compares IR, output and diagnostics byte for byte.
- [ ] Editor [LSP-EFFECTS-IMPLICIT]. Check: language-server tests for hover, go to definition, **Declare effect** and the arm quick fix, each applying the action and asserting unchanged diagnostics.

### Host operations as effects [EFFECTS-HOST]

- [ ] Model each host operation as an operation of its builtin effect with a default interpretation at the entry [EFFECTS-HOST-DEFAULT]. Check: the whole corpus compiles to identical IR before and after ([META-EFFECTS-PERF-HOST]).
- [ ] Substitute a host operation in a test. Check: corpus tests replace console output, the clock and a file read with static handlers and assert what was recorded, under every memory mode and wasm32.
- [ ] Target capability [EFFECTS-HOST-CAPABILITY]. Check: on wasm32 a file read covered by a substitute on every path builds and runs, and an uncovered one is rejected at the perform.

### Directed substitution [META-EFFECTS-LOCAL]

- [ ] Region and function targets [META-EFFECTS-LOCAL-TARGET]. Check: the spec's `report` example; a program where the same operation is substituted within one function and left real elsewhere, asserted from both paths; overlapping region and function substitutions resolved innermost first; rejected twins for an unknown and an ambiguous target.
- [ ] Selection [META-EFFECTS-LOCAL-SELECT]: substitutions stated by a test or entry, and a target profile in `osprey.toml` naming a substitution module. Check: the selection changes the cache key and `osprey expand` prints the substitutions in force.
- [ ] Unchanged performing code [META-EFFECTS-LOCAL-SUBSTITUTE]. Check: the performing module's inferred rows and diagnostics are equal with and without the substitution.

### Performance gates [META-EFFECTS-PERF]

- [ ] [META-EFFECTS-PERF-ZERO]: for each corpus static substitution the emitted IR equals, apart from names, the hand-written direct call of the arm's code.
- [ ] [META-EFFECTS-PERF-DYNAMIC]: a dynamic substitute's dispatch appears only in builds that select it, checked by IR inspection of a build without it.
- [ ] A benchmark in `src/toolchain/benchmarks/` comparing a local-effect program under a static substitute with the hand-written version; the result is recorded here with the machine named.

## Proof obligations

Each is stated in the proof kernel where the rule is within its reach and fails on a relevant mutation of the implementation ([formula and proof contract](../../specs/tooling/MathToCode.md)).

- [ ] [EFFECTS-IMPLICIT-SAME]: inserting the implied declaration preserves the checked program.
- [ ] [META-EFFECTS-LOCAL-TARGET]: a function-targeted substitution equals installing the same handler around every call of that function in the region.
- [ ] [EFFECTS-ROWS-PROOF-FIDELITY] `src/toolchain/benchmarks/proof/tools/EffectRows.lean` does not model `osprey-types/src/effect_rows/`. Effects are `Nat` with no operations, arguments, row variables or dynamic calls, and `discharge` ignores masks. That makes `handle_discharges_body` contradict [EFFECTS-MASK]: a masked requirement passes its handler with one fewer mask (`summary.rs` `discharged`). `entryValid` covers `UNHANDLED` but not `POLYMORPHIC` or `DYNAMIC` (`validate.rs:33-35`), and the mutants edit the Lean file. First, a regression test for a masked `perform` under its own handler. Then model operations, masks and the three entry faults. Acceptance: a mutant of `summary.rs` masking breaks a theorem.
- [ ] [EFFECTS-HOST-DEFAULT]: the default interpretation of each builtin effect is the runtime call the builtin made before this plan.

## Constraints

- Every task lands with executable positive and negative cases in both flavors; local and implicit effect programs also run under ownership, and existing corpus programs are expanded before new ones are added.
- [META-NO-HARM](../../specs/language/0056-Metaprogramming.md#the-existing-language-is-untouched-meta-no-harm) holds at every step: corpus output, diagnostics and IR are byte-identical for programs that use no local or implicit effects.
- Corpus, `failscompilation/`, IR and equivalence checks run in the existing CI phases without a new required job.
- No backend silently weakens multiplicity or cleanup guarantees; a missing capability is rejected before linking. Static discharge stays a separate checked pass, and MLIR stays an optional backend that cannot change source semantics.
- Keep the existing implementation where it satisfies the contract: no separate handler-object hierarchy when an ordinary closure is sufficient, and never a skip in place of a failure to claim a milestone.
