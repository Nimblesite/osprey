# Draft 7 gaps

The signed Draft 7 (`a7f5b1eea`) leaves these gaps. Each one needs your decision before implementation.

Since that time, several changes have been added to specs and plans, but the newer changes have not been signed off on.

## Instructions

- Address the gaps listed here and get sign-off on the changes between all agents before continuing on to any further spec/plan edits.
- Ignore current changes in the specs. They are not valid until we have sign-off.
- Create a new document that specifies the changes for these gaps.

## Gaps

1. **`extern` totality.** Rule 12 says a non-total `extern` carries `div` "unless explicitly declared total" but gives no syntax for that declaration.
   - Proposal: an empty effect row, `extern fn f(...) -> T ![]`.
2. **The deadline `d`.** The signed example writes `spawn(deadline: 50ms)`, but Osprey has no duration literal, and the current 0011 example uses `deadline: int`. The type and unit of `d` are undefined.
   - Proposal: an `int` reading of `monotonicMillis()`.
3. **The `token` in `spawnDaemon(token)`.** Its type is undefined, and so is the `DeadlineExceeded` type.
   - Proposal: keep the token as signed and define its type, rather than dropping it as I wrongly did.
4. **`try { … } finally { … }`.** The signed `withConnection` example uses this spelling, but no grammar has it.
   - Proposal: it desugars to the `Arith` handler's `finally` clause.
   - It's kernel-proved in `TryFinallyProofs.lean` (9 theorems, no axioms, 3 mutants rejected), and that proof stays in the gate only as evidence.
5. **`_` inside `Failure`.** Signed rule 7 makes a catch-all over an error's cases a compile error. After the `error type` keyword was removed, nothing enforces that, and the open note in 0007 stands.
6. **`GpuKernelError` (Codex's `eb4f3bc40`).** Signed rule 10 says a kernel fault is `Failure` carrying `ArithFault`. Codex's commit changed that without sign-off, and I've asked them on TMC to revert it.
