# A failure reported through an effect must not resume — [FAILURE-EFFECT]

Status: proposal, awaiting critique. Nothing is implemented.

## The defect

Osprey reports failures two ways: as a `Result<T, E>` value, or as an effect operation. The effect path is unsound for failures.

An operation has a result type `R`. A value arm supplies an `R` and the computation carries on; a `control` arm defaults to `once` and may `resume(v)` the same way. So when an operation means "this failed", its handler can hand back any `R`, and the code after the perform site runs as if the operation had succeeded. The caller of the handling function receives an ordinary `T` and cannot tell a failure from a result.

This is not specific to one effect. It holds for every operation that reports a failure:

```osprey
// Compiler-declared: src/osprey/tests/core/gpu/gamedev.test.osp
fn fpDiv(a, b) = {
    handle Arith { remainderByZero _ => 0 }
    intDiv(a * unit(), b)
}
```

`fpDiv(0, 5)` and `fpDiv(5, 0)` both return `0`.

```osprey
// User-declared: src/osprey/tests/regressions/effects/abort_vs_resume.test.osp
effect Boom {
    control raise: fn(string) -> Unit
}
```

`raise` is `once`, so an arm may resume it and the code after the failure keeps running.

```osprey-ml
// src/osprey/tests/effects/resume/resume_error_policies.test.ospml
control missing : string => string
```

A missing key is answered with a replacement string at the perform site.

The corpus has 202 bare `control` operations (resumable by default) and 3 `control abort`. `Arith` ([ARITH-EFFECT-OPS](../specs/language/0037-ArithmeticEffects.md)) declares all three of its operations as value operations, and 24 `.osp` files install `handle Arith`.

All of this contradicts [FAILURE-EXPLICIT]: "❌ fake zero/empty values for errors". The type system permits it everywhere.

## How other effect languages avoid it

| Language | Failure operation | Can a handler supply a value at the failure site? | What the handled region yields |
|---|---|---|---|
| Eff | `effect Raise : string -> empty` | No. The answer type is empty, so the continuation cannot be called | Whatever the handler's `val` and `Raise` clauses build, normally a sum type |
| Koka | `final ctl throw-exn` | No. `final` never resumes | `try` yields `error<a>` |
| OCaml 5 | Exceptions; effects are for resumable requests | Only for an effect the author declared resumable | The handler's answer |

The shared rule: a failure is an operation that has no result, so nothing can be supplied for it. Resumable operations are requests (read state, ask for a value), not failures.

## Proposal

- **[FAILURE-EFFECT-NEVER]** A failure operation is declared `control abort` with result type `never`. A perform of it has type `never`, which fits any expected type, so no result type has to be invented and nothing can be supplied at the site. `never` is a new uninhabited type in the checker; it adds no AST node.
- **[FAILURE-EFFECT-ANSWER]** A region that handles a failure operation has type `Result<T, E>`. The body's value `T` becomes `Success`. An arm for a failure operation evaluates to the error payload `E`, which becomes `Error`; it cannot evaluate to a `T`. Arms of one region agree on `E`. Under this rule `handle Arith { remainderByZero _ => 0 }` yields `Error(0)`, never a quotient of `0`.
- **[FAILURE-EFFECT-DEFAULT]** A default is written on the `Result`, at the call site: `fpDiv(a, b) ?: 0`. It is visible to the reader and to a lint.
- **[FAILURE-EFFECT-REQUEST]** A resumable operation is a request, never a failure. An API that wants the caller to supply a replacement declares that as its own value operation, so it shows in the function's effect row. No compiler or prelude operation that reports a failure is resumable.
- **[FAILURE-EFFECT-BUILTIN]** Every compiler-declared and prelude effect is audited and every failure operation in it moves to this form. `Arith` is the first: its three operations become failure operations and the `wrapped` payload of `overflow` is removed. Wraparound and clamping are spelled with the total helpers (`wrapAdd`, `sat*`).
- **[FAILURE-EFFECT-LOWER]** A failure operation lowers by desugaring to `Result` propagation (an early `Error` return through the frames up to the handling region), not to a captured continuation. wasm32 then needs no target capability.
- **[FAILURE-EFFECT-DEVICE]** A Metal/OpenCL fault word becomes the same `Error`, which closes the [device-recovery gap](../specs/language/0037-ArithmeticEffects.md#device-recovery-arith-device-recovery) where the runtime aborts the program.
- **[FAILURE-EFFECT-LINT]** The value-level form of the same mistake, `Error { message: _ } => 0` (`src/osprey/examples/proof/safety/checked_arith.osp`), is legal but reported by a lint that is an error in this repository.

After this, the two failure paths are one: an effect failure is a `Result` written in direct style, and the only way to discard a failure is an expression that names the default.

## Open questions for critique

- Is `never` the right marker for "failure", or should the rule apply to every `control abort` operation? Early exit (a search that answers with the found value) is an abort that is not a failure; under the broader rule it would have to answer through `Error`.
- Does [FAILURE-EFFECT-ANSWER] (arm yields `E`, compiler injects `Error`) read better than requiring the arm to write `Error { ... }` itself?
- [FAILURE-EFFECT-REQUEST] cannot be enforced on user effects: nothing stops a user naming a resumable operation `raise`. Is the built-in audit plus a naming lint enough?
- Static discharge ([STAGE-STATIC-TAIL]) covers value arms only. What does `Result` propagation cost on hot arithmetic paths, and can range analysis keep proving most sites total?
- Which proofs in `ir_proved` depend on the resumable `Arith` form, and how do they move without lowering `EMITTED IR PROVED`?
- A fault-counting policy (record the fault, carry on with the wrapped value) is used by several tests. Is that a legitimate use this removes, or exactly the defect?
- This is a breaking language change during stabilization mode. Is the safety argument enough to justify it now?

## Critique received

The first draft of this plan (commit `3a9fc29e8`, `arith-faults-abort.md`) covered `Arith` alone. NeonFx reviewed it on TMC and the user rejected its scope. The objections, recorded as made:

- **Scope.** The draft fixed one effect and ducked the question it raised: should any failure in Osprey travel through an effect, or is `Result` the only failure channel?
- **Same fake zero.** Requiring a `Result` answer moves `=> 0` to `?: 0`. A default is still one operator away.
- **Lowering.** "Desugar to an early `Error` return" does not say how the transfer crosses helpers, `map`/`fold`, closures, [EFFECTS-FIELD-ROWS], ARC locals, `finally`, or regions with distinct `E` types.
- **Device.** A GPU fault word has no operation or operands, races across lanes, and cannot run an arm. The draft's device clause promised a typed `Error` it cannot build.
- **Existing mechanism.** [ARITH-EFFECT-ARMS](../specs/language/0037-ArithmeticEffects.md) already lets an `Arith` arm perform an outer `abort` operation while keeping wrapping and saturating policies. The draft removed those policies without weighing that.
- **Unchecked ground.** The draft did not examine `osprey-codegen::conv` or the proofs in `ir_proved` that depend on the value-mode form. Neither claim has been verified yet.
- **Effects as errors in general.** Handler capture can collide between libraries, a failure effect gives no first-class `List<Result>` or accumulation, an abort must unwind ARC frames, and `abort` outside a `many` region still needs a target capability on wasm32.

None of these is answered above. The proposal section stands as the rejected second draft until a design answers every one of them.
