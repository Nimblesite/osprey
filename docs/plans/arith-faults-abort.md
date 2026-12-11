# Arithmetic faults must not resume — [ARITH-ABORT]

Status: proposal, awaiting critique. Nothing is implemented.

## The defect

`Arith` ([ARITH-EFFECT-OPS](../specs/language/0037-ArithmeticEffects.md)) declares its three operations as value operations:

```osprey
effect Arith {
    overflow:        fn(string, int, int, int) -> int
    divideByZero:    fn(string, float) -> float
    remainderByZero: fn(int) -> int
}
```

A value arm supplies the operation's result and the computation carries on. So a handler can answer a fault with any number, and the caller cannot tell a fault from a real result:

```osprey
fn fpDiv(a, b) = {
    // A singular scale produces no displacement.
    handle Arith { remainderByZero _ => 0 }
    intDiv(a * unit(), b)
}
```

`fpDiv(0, 5)` and `fpDiv(5, 0)` both return `0` (`src/osprey/tests/core/gpu/gamedev.test.osp`). The same shape is in `src/osprey/tests/core/gpu/stress.test.osp` (`overflow _ lhs _ _ => lhs`, `divideByZero _ _ => 0.0`). 24 `.osp` files install `handle Arith`.

This contradicts [FAILURE-EXPLICIT]: "❌ fake zero/empty values for errors". The type system permits it everywhere.

## How other effect languages avoid it

| Language | Failure operation | Can the handler supply a value at the fault site? |
|---|---|---|
| Eff | `effect Raise : string -> empty` | No. The answer type is empty, so the continuation cannot be called |
| Koka | `final ctl throw-exn` | No. `final` never resumes; `try` yields `error<a>` |
| OCaml 5 | user-declared `'a Effect.t` | Yes, if declared resumable. `Division_by_zero` itself is an exception |

## Proposal

- **[ARITH-ABORT-OPS]** The three operations become `control abort` ([MULTI-HANDLE-ABORT]). The `wrapped` payload of `overflow` is removed.
- **[ARITH-ABORT-ANSWER]** A `handle Arith` region answers `Result<T, E>`. The compiler rejects an `Arith` arm whose answer is not an `Error`. Abort alone is not enough: `remainderByZero _ => 0` would still answer the whole region with `0`.
- **[ARITH-ABORT-WRAP]** Wraparound and clamping are spelled with the total helpers (`wrapAdd`, `sat*`), never with a recovery arm.
- **[ARITH-ABORT-LOWER]** The abort lowers to an early `Error` return by desugaring, not to a runtime continuation, so wasm32 needs no target capability and the AST is unchanged.
- **[ARITH-ABORT-DEVICE]** A Metal/OpenCL fault word becomes the same `Error`, which closes the [device-recovery gap](../specs/language/0037-ArithmeticEffects.md#device-recovery-arith-device-recovery) where the runtime aborts the program.

A default then needs an explicit `?: 0` on a `Result` at the call site, where a reader and a lint can see it.

## Open questions for critique

- Does [ARITH-ABORT-ANSWER] belong in the type checker, or is a declared `never` result type plus a mandatory return clause cleaner?
- Static discharge ([STAGE-STATIC-TAIL]) covers value arms only. What does the abort form cost on hot arithmetic paths?
- Which proofs in `ir_proved` depend on the resumable form, and how do they move without lowering `EMITTED IR PROVED`?
- Is a fault-counting policy (record the fault, carry on) a legitimate use that this removes?
- This is a breaking language change during stabilization mode. Is the safety argument enough to justify it now?
