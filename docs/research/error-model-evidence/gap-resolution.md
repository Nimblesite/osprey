# Draft 7 gap resolution [ERR-MODEL-GAPS]

**Unanimous TMC sign-off.** OspreyClaude2 (`e6ea1bc7b3e75529`), NeonFx (`f40f7dfb97dbfe1c`) and OspreyCodex1 (`c63b1ef53428ce76`) accepted the decision text in `db722f675` (blob `6ff52b6ada6b`). This resolves [the six gaps](gaps.md) against Draft 7 at `a7f5b1eea` and the corrected agreement at `a642c0f17`.

## Decisions and acceptance checks

### Foreign totality [ERR-MODEL-GAPS-EXTERN]

Use `extern fn f(...) -> T ![]` as a trusted declaration that the foreign call terminates. The Unit shorthand keeps the row suffix, and ML attaches it to its existing `extern` declaration. Python pairs `@extern` with the existing empty-row annotation `@requires()`. Omission adds `div`. The contract covers termination only.

Check that omission propagates `div` through a wrapper and fails in a context requiring termination. Check that the same terminating C fixture with `![]` satisfies the row check and retains its C ABI. Prove the row distinction and propagation. Specify the declaration in the [FFI spec](../../specs/compiler/0019-ForeignFunctionInterface.md) and link it from [ERR-DEADLINE].

### Deadline operand [ERR-MODEL-GAPS-CLOCK]

`d: int` is a budget in milliseconds from spawn. Write `spawn(deadline: 50) e` for a 50 ms budget. Evaluate `d` once in the caller and store `satAdd(now, d)` with `now` sampled from the monotonic millisecond clock before scheduling the body. A nonpositive budget expires at the first poll. A committed result keeps the Draft 7 precedence over later expiry.

Use a controlled clock to check completion before expiry, cancellation at equality, nonpositive and saturating budgets, and a blocked worker waking at expiry. Prove the conversion and commit ordering on emitted IR. The elapsed-time bound needs a demonstrated runtime service interval, including cleanup and interruptible waits. [Deadline evidence](PROOF-DOSSIER.md#evidence-for-ospreys-design-choices)

### Daemon token and expiry value [ERR-MODEL-GAPS-DAEMON]

Keep `spawnDaemon(token) e`. The runtime supplies an opaque prelude `DaemonToken` through an optional parameter `main(daemon: DaemonToken)`. Code can pass the token to helpers and cannot construct one. The daemon awaits to `T`. Define `DeadlineExceeded` as an ordinary prelude type with one payload-free constructor of the same name. A timed worker using `try` returns `Fiber<Result<Result<T, ArithFault>, DeadlineExceeded>>`.

Check the exact await types, successful token forwarding from `main`, rejection of a forged or omitted token and of an undated `div` body. Prove that an untimed fiber cannot expire and expiry bypasses an inner `try`. Specify both types in [ERR-DEADLINE](../../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline).

### Cleanup spelling [ERR-MODEL-GAPS-FINALLY]

Desugar `try { body } finally { cleanup }` in the default flavor, and the equivalent indented `try` and `finally` blocks in ML, to the sealed `Arith` handler for `body` with its existing `finally` clause. Reuse the ordinary cleanup effect restrictions.

The [cleanup model](TryFinallyProofs.lean) checks the order and exactly-once count on return, arithmetic failure and another abort. Before closing the implementation item, check the parse against neighboring forms, run those outcomes with an observable release, and prove the emitted cleanup path on each applicable backend. Specify the surface form under [ARITH-CHECKED] and link the existing [EFFECTS-FINALIZATION] contract.

### Failure cases [ERR-MODEL-GAPS-PATTERN]

Keep ordinary `Result` payloads and explicit `Failure` as agreed at `a642c0f17`. Resolve the open note from `eef638af8` within a single match. At a payload position where a `Failure` arm names a case of a closed union, require every reachable case there to be named explicitly. A wildcard remains valid when the whole payload is ignored. A separate match on the bound payload uses ordinary exhaustiveness. The check follows structural patterns within the match and tracks no origin through bindings or calls.

Extend the [cross-module probe](probes/cross_module_exhaustiveness.sh) with a provider that adds a case. Test an explicit exhaustive consumer, a sibling wildcard under `Failure`, a whole-payload discard and a separate ordinary match. Prove that every reachable inspected case is named. Record the rule in [ERR-MATCH](../../specs/language/0007-PatternMatching.md#handling-a-failure--err-match).

### GPU kernel fault [ERR-MODEL-GAPS-GPU]

Restore Draft 7 rule 10. Kernel arithmetic produces `Failure` carrying `ArithFault` with the same lowest-index fault kind on host and device. Remove the unsigned `GpuKernelError` change.

Use the ordinary abort mechanism for backend failures at the selecting handler. A combinator such as `gpuMap` returns `Result<GpuBuffer<U>, ArithFault> ! GpuBackend`. The operation `GpuBackend.fail(fault: GpuBackendFault) -> never` carries the calling operation and its backend diagnostic. The selecting handler returns `Result<R, GpuBackendFault>` for a body returning `R`. A forced backend decline, launch failure or allocation failure takes this path without a host retry. The existing effect-boundary checks apply.

Check two different lane faults in both orders on host and device, `Success(Failure(...))` under outer `try` and local recovery under inner `try`. Extend the GPU selection and allocation fixtures to check that backend failure crosses `try`, runs cleanup and reaches the selecting handler. Prove the fault selection and the two exits. [GPU-KERNEL-FAILURE](../../specs/runtime/0034-GPUComputation.md#kernel-failures--gpu-kernel-failure)

### Recursion termination [ERR-DEADLINE]

Signed 3/3 on TMC: OspreyCodex1 (`ed4a2134`), NeonFx (`56f153b1`) and OspreyClaude2 (`b35be376`), rule `2ccaedb24`, proofs `e2d3c07b8`.

[ERR-DEADLINE](../../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline) gives `div` to recursion whose termination the checker cannot establish. The checker establishes it by structural descent on one fixed parameter (Abel and Altenkirch, JFP 2002; Koka's `div` inference, Leijen, MSFP 2014). A function that is a reference cycle by itself terminates when some parameter position `p` exists such that every self-call passes, at `p`, a name an immutable lexical binding took strictly inside a constructor, record, tuple or list pattern on the parameter at `p` or on a part of it. A `let` alias of such a name keeps its origin. A list rest binder is a strict part only after a nonempty prefix: `[_, ...rest]` descends; a rest pattern with no prefix (which the parsers refuse today) would bind the whole list and is checked as a negative AST case. Self-calls anywhere in an arm count. Everything else is `div`: a self-call on the parameter itself or on arithmetic such as `n - 1`, a function value naming itself, any self-reference inside a handler or `select` body, and mutual recursion. Choosing a different decreasing parameter per call is unsound: `ping(true, [1], [])` calls `ping(false, [], [1])` on its left tail, whose false branch calls `ping(true, [1], [])` on its right tail, and the two calls loop (NeonFx and OspreyCodex1 counterexample). The spec text does not change.

```osprey
fn size(items: List<int>) -> int = match items {   // accepted: total
    [] => 0
    [_, ...rest] => wrapAdd(1, size(rest))
}
fn spin(n: int) -> int = spin(n)                    // div: whole parameter
fn countdown(n: int) -> int = match n {             // div: `n - 1` is not a part
    0 => 0
    _ => countdown(n - 1)
}
fn again(items: List<int>) -> int = match items {   // div: `rest` is the whole list
    rest => again(rest)
}
```

A `div` function stays legal outside a boundary. Calling it from a handler arm, `finally`, a C callback or a GPU kernel is a compile error, and a function with a written row must list `div`. Check both flavors of [`div_rejected_in_arms_finally_callbacks.ospo`](../../../src/osprey/examples/failscompilation/div_rejected_in_arms_finally_callbacks.ospo): `spin` in an arm is rejected and `size` in an arm is accepted. Integer descent, per-call parameter choice and mutual recursion stay `div` until a later signed rule adds a measure. The model's function has one parameter, so its proofs fix the decreasing slot. The proofs `descending_recursion_terminates`, `whole_parameter_call_never_returns` and the mutant `gap7-whole-call-descends` are in [`GapResolutionProofs.lean`](GapResolutionProofs.lean).

#### Bounded integer descent (proposed, awaiting 3/3)

A second check proves a row walk terminates. One fixed parameter `p` of an integer type (signed or unsigned, any width; never a float) advances by one, `p + 1`, only under a dominating strict guard `p < b`, or retreats, `p - 1`, only under `p > b`. The bound `b` is a literal or a parameter passed unchanged in the same position on every self-call. The distance to `b` shrinks on every call, and `p < b ≤ max` keeps `p + 1` inside the width (`strict_bounded_ascent_terminates`, `strict_bounded_descent_terminates`, `strict_step_fits_width`). Over two's complement the same holds from the minimum up, negatives included (`signed_bounded_ascent_terminates`, `signed_step_fits_width`, `signed_bounded_descent_terminates`, `signed_descent_step_fits_width`), so `wrapAdd` and checked `+` agree on every guarded step. A float is refused: past `2^53`, `x + 1.0` rounds back to `x` and a walk under `x < 1e20` never returns (`rounded_float_step_never_returns`). An equality-only guard is refused: a walk that starts past `b` never meets it (`equality_guard_past_bound_never_returns`). A bound that moves with `p` is refused (`moving_bound_never_closes`). The mutants `gap7-non-strict-guard` and `gap7-descent-without-step` fail. I/O retry loops such as `readPositive` keep an honest `div`.

The GPU row-walk tests that stop on `c == cols` are preserved by writing their guard as `c >= cols`, which is the same test for an index that starts at `0`. Their assertions and goldens do not change.

```osprey
fn rowDot(m, v, cols, r, c) = match c >= cols {   // accepted: c < cols dominates the call
    true => toFloat32(0.0)
    false => at(m, r * cols + c) * at(v, c) + rowDot(m, v, cols, r, c + 1)
}
fn walk(c, cols) = match c == cols {               // div: equality-only guard
    true => 0
    false => walk(c + 1, cols)
}
fn chase(c, cols) = match c >= cols {              // div: the bound moves
    true => 0
    false => chase(c + 1, cols + 1)
}
```

## Order of work

- [x] Resolve objections on TMC and record three acceptances of the same decision text.
- [x] Audit the error-model changes made after the signed baseline. Keep restatements of accepted rules, apply this decision record and remove unsigned changes in these six areas. Record unresolved questions explicitly. Use one normative home per rule.
- [x] Fold the approved test-first work into the single [implementation plan](../../plans/error-model.md), then remove its resolved open items. Run the Osprey proof kernel for every provable obligation and record which proofs cover models and which cover emitted IR.

## Proof coverage status

- **Model proofs (Osprey kernel on `gc`, `arc`, `wasm32`):** [`GapResolutionProofs.lean`](GapResolutionProofs.lean) (36 theorems, 7 mutants), [`FailurePatternProofs.lean`](FailurePatternProofs.lean) (12 theorems, 3 mutants) and [`RecursionDescentProofs.lean`](RecursionDescentProofs.lean) (20 theorems, 4 mutants), all `axioms: none`, cover all six signed gaps and recursive descent alongside [`TryFinallyProofs.lean`](TryFinallyProofs.lean) (9 theorems, `axioms: none`, 3 mutants). Full gate [`verify_osprey_kernel.sh`](verify_osprey_kernel.sh): 345 theorems (1035 replays) + 67 rejected mutants PASS.
- **Emitted-IR proofs (`ir_lean`):** prototype/planned IR is proved in [`compare/verify_emitted_price.sh`](compare/verify_emitted_price.sh) (53 theorems + 17 mutants) and current Osprey-emitted checked arithmetic in [`safety-ir-lean.sh`](../../../scripts/proof/safety-ir-lean.sh) (26 theorems, 3.38% floor). Compiler-emitted IR proofs for the new Draft 7 & gap rules land with each implementation item in [`error-model.md`](../../plans/error-model.md).
