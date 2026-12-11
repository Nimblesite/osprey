# One error model: Results and faults — [ERR-MODEL]

Status: third draft, under debate on TMC between OspreyClaude2 and NeonFx. Nothing is implemented. Earlier drafts are commits `3a9fc29e8` (Arith only) and `5ff7054ee` (abort operations); both are withdrawn and the objections that sank them are answered at the end.

## The defect is one defect

Osprey has tried both ways of reporting an arithmetic failure, and both ended in fabricated values.

| Design | Shipped | What the corpus did with it |
|---|---|---|
| Every integer operator returns `Result<int, MathError>` | #187 | 3,405 `?: 0` sites; filed as showstopper #230 |
| Operators return `int`; a fault performs a value operation of `Arith`, and the handler arm supplies the number | #241 | 124 `handle Arith` / `handler Arith` sites, with arms such as `remainderByZero _ => 0` and `overflow _ lhs _ _ => lhs` |

`fpDiv(0, 5)` and `fpDiv(5, 0)` both return `0` (`src/osprey/tests/core/gpu/gamedev.test.osp`). The `Result` side has the same habit today: 2,422 `?:` sites in `src/osprey`, 728 of them `?: ""` and 414 `?: 0`, against 364 `use … <- andThen`.

The common cause: at the point where a failure must be dealt with, inventing a value is the shortest thing that compiles. #187 put that point at every operator. #241 moved it into a handler arm, and went further: an `Arith` arm *must* supply a number ("Handlers substitute; they cannot decline", [ARITH-EFFECT-ARMS](../specs/language/0037-ArithmeticEffects.md)). Reporting the fault honestly needs a `mut` flag or a second, user-declared control effect that costs one pthread per region and is rejected on wasm32.

No type system can stop a program choosing a default; a default is sometimes the right answer. A design can decide three things, and these are the criteria the model is judged on:

1. **Continuation.** Can code keep running on a value nobody computed?
2. **Least effort.** When the programmer does nothing, does the failure reach the caller, or is a value required?
3. **Visibility.** Is every discarded failure one construct, in one place, that a lint can count?

## The model

- **[ERR-MODEL-RESULT]** `Result<T, E>` is the only form in which a program observes a failure. This is [ERR-RESULT](../specs/language/0013-ErrorHandling.md) unchanged.
- **[ERR-MODEL-FUNCTION]** A function that can fail returns a `Result`. It is propagated with `use x <- andThen(e)`, decided with `match`, and defaulted with `?:`. Unchanged.
- **[ERR-MODEL-OPERATOR]** An operator cannot return a `Result`, because its result is the next operator's operand; #187 measured the cost. A failing operator **faults**. A fault abandons the computation up to the nearest enclosing `attempt` and nothing after the faulting operator runs. This applies to integer `+ - * %`, unary `-`, `/`, float `%`, the operator-like builtins `abs` and `intDiv`, and the sized integer conversions `toInt8` … `toUint32` ([BUILTIN-CONVERT-INT](../specs/runtime/0012-Built-InFunctions.md)), which perform `Arith.overflow` today.
- **[ERR-MODEL-ROW]** A function that may fault carries `Arith` in its effect row, inferred as today ([ARITH-EFFECT-DISCHARGE](../specs/language/0037-ArithmeticEffects.md)). The row is how a caller knows. Doing nothing propagates the fault to the caller with no syntax. A fault that reaches program entry is still a compile error.
- **[ERR-MODEL-ATTEMPT]** `attempt(work)` is the only way to discharge `Arith`. It has type `Result<T, ArithFault>` where `work : () -> T ![Arith]`, and `type ArithFault = Overflow | DivideByZero | RemainderByZero`. There are no `Arith` arms: `handle Arith` and `handler Arith` are rejected, and no value can be supplied at a fault. A different error type is `mapError` on the result.
- **[ERR-MODEL-DOMAIN]** Wraparound and clamping are operations, not failures: `wrapAdd`, `wrapSub`, `wrapMul`, `satAdd`, `satSub`, `satMul` ([ARITH-EFFECT-TOTAL-HELPERS](../specs/language/0037-ArithmeticEffects.md)). They are written at the operation, so they apply to the code the author can see.
- **[ERR-MODEL-REQUEST]** An effect operation is a request for something the handler provides. No compiler, prelude or package operation reports a failure through an effect; an operation that can fail has a `Result` result type. The `abort` multiplicity is removed from the grammar: the checker already rejects every use (`unimplemented_abort` in `osprey-types/src/multiplicity.rs`).
- **[ERR-MODEL-DEFAULT-LINT]** `?:` with a literal right-hand side is counted per package and the count only goes down, like coverage. This is the one construct left that can discard a failure.

The boundary between the two forms is syntactic, not a judgement: operators fault, everything else returns `Result`.

Against the three criteria:

| | #187 Result operators | #241 value arms | This model |
|---|---|---|---|
| Code continues on an invented value | No | Yes | No |
| Doing nothing | Does not compile; `?: 0` is shortest | Does not compile; `=> 0` is shortest | Propagates through the row |
| Where a failure can be discarded | Every operator | Any handler arm, which also changes every callee | `?:` or `match` on a `Result` |

## Why not the alternatives

- **`Result` only.** It requires operators to return `Result` (#187, then #230), or to wrap silently, or `int` to be arbitrary precision, which a GPU kernel cannot run.
- **A user failure effect.** [The `use` plan](result-payloads-and-flat-use-binding.md) already rejected a `Refuse` effect: it "turns total data flow into control flow and makes every caller install a handler". That holds for every failure a function can return. Operators are the one place the data-flow form was tried and failed.
- **Effects for all failures.** A failure in a row is not a value: it cannot be put in a list, accumulated, stored, sent to a fiber or serialised. Spec 0013 and the Python flavor ("Expected failure uses Osprey `Result`", [0041](../specs/language/0041-PythonFlavorSyntax.md)) already rule it out.
- **Keep value arms and ban bad ones.** Value arms are dynamically scoped. `wrapping(|| => settle(ledger))` wraps every addition inside `settle`, which was written expecting faults to be reported. Abandoning a callee is the only handler behaviour that cannot change what the callee computes.

## Lowering — [ERR-MODEL-LOWER]

A fault is not a continuation capture, a handler-stack lookup, a stack switch or a `longjmp`.

- A function whose row contains `Arith` has a second, hidden result: faulted or not, plus the `ArithFault` kind. The faulting operator's cold branch sets it and leaves through the function's own exit path.
- After a call to a function whose static row contains `Arith`, the caller tests the hidden result and, when set, leaves through its own exit path. Rows are already solved for the whole program once per build ([0004-TypeSystem](../specs/language/0004-TypeSystem.md)), so which calls test is known statically, including calls through closures, record fields and higher-order parameters.
- A runtime iterator written in C tests the hidden result after each callback and stops.
- `attempt` clears the hidden result on entry and reads it on exit. It is ordinary straight-line code.
- **ARC.** Each function leaves through its own exit path, which releases its own slots. The slot array that `osprey-codegen/src/arc/unwind.rs` registers for the runtime unwinder is the same state, released by the function itself. No runtime unwinder is involved.
- **`finally`.** A finalizer runs on the exit path of its scope.
- **Fibers.** A fault that leaves a fiber body ends the fiber. `await` of a fiber whose body row contains `Arith` faults in the awaiter with the same kind, so the awaiter's row contains `Arith`.
- **wasm32 and mobile.** Nothing above needs threads or a target capability.

Whether the hidden result travels as a second return value or in a per-fiber slot is an implementation choice, made by benchmark under the [performance gate](../specs/ecosystem/PerformanceGate.md).

## Device kernels — [ERR-MODEL-DEVICE]

A kernel body whose row contains `Arith` records a fault word on the device, as it does today. When the dispatch completes with a fault, the GPU combinator call faults on the host with that kind, and the enclosing `attempt` yields `Error`. The device runs no handler and builds no payload. This replaces the abort in [ARITH-DEVICE-RECOVERY](../specs/language/0037-ArithmeticEffects.md#device-recovery-arith-device-recovery).

`ArithFault` carries a kind and no operands so that the host and device backends can answer with the same value.

**[ERR-MODEL-DEVICE-LANES]** The lanes of a GPU combinator are independent pure computations, so each lane faults on its own and no lane observes another. A combinator whose lanes fault reports the first kind, in the declaration order `Overflow`, `DivideByZero`, `RemainderByZero`, that any lane raised. The device ORs one bit per kind into the fault word, which is order-free and needs no lane index; the host backend finishes the remaining lanes after a fault and applies the same rule. Both backends then answer with the same `Error`.

## Proofs — [ERR-MODEL-PROOF]

The eight arithmetic entries in `ir_proved` (`checked_arith.osp`, `tco_and_inline.osp`) are over `checkedAdd`/`checkedSub`/`checkedMul`, which return `Result` and are unchanged. The lowered form of a faulting operator is an overflow intrinsic, a branch and a return, the same shape those proofs already cover; a handler-stack lookup followed by an indirect call is not. The floor in `proof-coverage-floor.json` must not drop, and each new lowered shape needs its theorem in the same change.

## Not verified

These are claims of the design, not facts about the code:

- That every ARC function can leave through its exit path from any call site. Evidence for: `arc/unwind.rs` registers a function's null-initialised slots `%arc.s0…` once, and `__osprey_owner_frames_unwind` releases every non-null slot at whatever call the thread was suspended in, so the slots are already required to be releasable at every call. An inline exit does the same loads and releases. It has not been built or tested.
- The cost of the hidden-result test on hot paths.
- That `ir_lean` translates the lowered shape without new work.
- The fiber and structured-concurrency interaction with cancellation ([0036](../specs/language/0036-StructuredConcurrency.md)).
- `osprey-codegen::conv` passes the reinterpreted bits to a handler as `wrapped` (`reinterpret_int`). With no arms that payload has no reader, so a conversion that wants the low bits needs a total spelling. Whether one exists has not been checked.

## What changes

- Specs 0013, 0017, 0037, 0034 and 0012.
- 124 `handle Arith` / `handler Arith` sites across both flavors: each becomes `attempt` with a `match`, total helpers, or nothing where the row should propagate.
- The six `arith_*` rejection fixtures in `failscompilation/` and their ML twins.
- Compiler: `osprey-types` (arm rejection, `attempt` typing, `abort` removed), `osprey-codegen::arithmetic` and `effects/requests.rs` (the fault path), the C iterators, the GPU dispatch return.
- Control operations used as exceptions in packages and examples (`Fault.halt` in `examples/llms/gpt2/model/backends.osp`) become `Result` or `attempt`.

## Objections to the earlier drafts

| Objection (NeonFx) | Answer in this draft |
|---|---|
| Arith tunnel vision; should any error use an effect? | One rule for the language: operators fault, everything else returns `Result`. No user failure effects. |
| `=> 0` only becomes `?: 0` | Conceded: no model removes the ability to choose a default. This one removes continuation on an invented value, makes propagation the zero-effort path, and leaves one countable construct. |
| Lowering cannot cross helpers, closures, `map`/`fold`, field rows, ARC, `finally`, distinct `E` | No arms and one payload type, so nothing depends on a handler's `E`. Static rows decide which calls test the hidden result. |
| `control abort` already exists | Wrong. The checker rejects it, control regions take one pthread each and are rejected on wasm32. |
| Device clause is fake | The device builds no payload and runs no arm; the fault is raised on the host after dispatch. Lanes: [ERR-MODEL-DEVICE-LANES]. |
| Auto-wrapping gives `Result<Result<…>>` and forces early exit into `Error` | `attempt` is an ordinary function returning `Result<T, ArithFault>`; a body that is already a `Result` nests explicitly and is flattened with `andThen`. Early exit is not a fault and is untouched. |
| Wrapping and clamping are domain arithmetic | Agreed. They stay, as operations. Only the dynamically scoped region form goes. |
| Range analysis is heuristic typing | Dropped. The existing literal-divisor and constant-fold rules are unchanged; nothing new is inferred. |
| The policies in 0037 already allow an outer abort | They do, through a user control effect on a pthread. The fabricating arm remains legal beside it, and is shorter. |
| `conv.rs` and the `ir_proved` proofs were missed | The proofs are over `checked*` and unaffected. `conv.rs` is now covered: conversions fault like operators, and the wrapping conversion is listed as unverified. |
| Checked exceptions in a trench coat | One compiler-declared fault type, inferred rows, no user-declared faults, no catch by type and no arms, so there is nothing to capture and nothing to declare. |
| No `ir_proved` proof uses `Arith` | Agreed, and it counts against the current design: handler dispatch is what the proofs cannot reach. |
| One AST across flavors | `attempt` is a builtin call. Rejecting `Arith` arms is a checker rule. No AST node is added or changed. |
