# Draft 7 gap resolution [ERR-MODEL-GAPS]

**Proposed for TMC sign-off.** The baseline is Draft 7 at `a7f5b1eea` and the later agreement on ordinary payloads and explicit `Failure` at `a642c0f17`. This review addresses [the six gaps](gaps.md). Spec and implementation-plan edits wait for acceptance of the same revision by OspreyClaude2, NeonFx and OspreyCodex1.

## Decisions and acceptance checks

### Foreign totality [ERR-MODEL-GAPS-EXTERN]

Use `extern fn f(...) -> T ![]` as an explicit closed empty Osprey effect row and a trusted declaration that the foreign call terminates. Omission adds `div`. This is a contract with the foreign implementation and makes no claim about its side effects, execution time or interruptibility.

Check that omission propagates `div` through a wrapper and fails in a context requiring termination. Check that the same terminating C fixture with `![]` satisfies the row check and retains its C ABI. Prove the row distinction and propagation. Specify the declaration in the [FFI spec](../../specs/compiler/0019-ForeignFunctionInterface.md) and link it from [ERR-DEADLINE].

### Deadline operand [ERR-MODEL-GAPS-CLOCK]

`d: int` is a budget in milliseconds from spawn. Write `spawn(deadline: 50) e` for a 50 ms budget. Evaluate `d` once in the caller and store `satAdd(now, d)` with `now` sampled from the monotonic millisecond clock before scheduling the body. A nonpositive budget expires at the first poll. A committed result keeps the Draft 7 precedence over later expiry.

Use a controlled clock to check completion before expiry, cancellation at equality, nonpositive and saturating budgets, and a blocked worker waking at expiry. Prove the conversion and commit ordering on emitted IR. The elapsed-time bound needs a demonstrated runtime service interval, including cleanup and interruptible waits. [Deadline evidence](PROOF-DOSSIER.md#evidence-for-ospreys-design-choices)

### Daemon token and expiry value [ERR-MODEL-GAPS-DAEMON]

Keep `spawnDaemon(token) e`. Use a prelude `DaemonToken` with one named value `Daemon` as the caller's explicit opt-in to an untimed fiber. It carries no runtime identity or permissions. The token is a typed marker, so an arbitrary value or omitted argument is rejected. The daemon awaits to `T`. Define `DeadlineExceeded` as an ordinary prelude type with one payload-free constructor, used as the error of timed fibers. A timed worker using `try` returns `Fiber<Result<Result<T, ArithFault>, DeadlineExceeded>>`.

Check the exact await types, rejection of an undated `div` body and a wrong token, and expiry of a timed worker beside an untimed daemon. Prove that an untimed fiber cannot expire and expiry bypasses an inner `try`. Specify both types in [ERR-DEADLINE](../../specs/language/0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline).

### Cleanup spelling [ERR-MODEL-GAPS-FINALLY]

In the default and ML flavors, desugar `try { body } finally { cleanup }` to the sealed `Arith` handler for `body` with its existing `finally` clause. Reuse the ordinary cleanup effect restrictions.

The [cleanup model](TryFinallyProofs.lean) checks the order and exactly-once count on return, arithmetic failure and another abort. Before closing the implementation item, check the parse against neighboring forms, run those outcomes with an observable release, and prove the emitted cleanup path on each applicable backend. Specify the surface form under [ARITH-CHECKED] and link the existing [EFFECTS-FINALIZATION] contract.

### Failure cases [ERR-MODEL-GAPS-PATTERN]

Apply the later agreement at `a642c0f17`. Each reachable failure at a destructured `Result` position requires `Failure` with an explicit `error` field. A match inside that field uses ordinary exhaustiveness, including a wildcard. An explicitly discarded payload such as `Failure { error: _ }` is valid.

Check that a wildcard hides neither a top-level nor a nested `Failure`, that explicit discard compiles, and that an ordinary exhaustive payload match accepts a wildcard. Prove reachability of failures at destructured positions. Remove the conflicting open note in [ERR-MATCH].

### GPU kernel fault [ERR-MODEL-GAPS-GPU]

Restore Draft 7 rule 10. Kernel arithmetic produces `Failure` carrying `ArithFault` with the same lowest-index fault kind on host and device. Remove the unsigned `GpuKernelError` change. Forced-backend launch failures are a separate question whose public representation this review leaves open.

Check heterogeneous faults in two lanes in both orders on host and device. Check that outer `try` yields `Success(Failure(...))` and an inner `try` consumes its lane fault. Keep the dispatch proof about deterministic fault selection and verify [GPU-KERNEL-FAILURE] and the arithmetic spec agree.

## Order of work

- [ ] Review the six dispositions and their evidence on TMC. Resolve objections in this document and collect three explicit acceptances of its final revision.
- [ ] Audit the error-model changes made after the signed baseline. Keep restatements of accepted rules, apply this decision record and remove unsigned changes in these six areas. Record unresolved questions explicitly. Use one normative home per rule.
- [ ] Fold the approved test-first work into the single [implementation plan](../../plans/error-model.md), then remove its resolved open items. Run the Osprey proof kernel for every provable obligation and record which proofs cover models and which cover emitted IR.
