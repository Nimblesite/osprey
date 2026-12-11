# Arithmetic Effects

**Status:** target design [ERR-MODEL-SEVEN], not implemented. Work and evidence: [error-model plan](../../plans/error-model.md).

## The guarantee — [ARITH-TOTAL]

Arithmetic never traps, wraps silently or fakes a value. Every fallible site is exactly one of: proved total (a nonzero literal divisor, a constant fold, IEEE float closure); inside a `try`; or in a function whose row carries `Arith` to a caller that is. Anything else is a compile error. Zero-divisor and `MIN / -1` guards branch before the faulting instruction; `MIN % -1` is `0`.

## The model — [ARITH-EFFECT]

`Arith` is a sealed, compiler-declared effect whose operations are `control abort -> never`. User code cannot redeclare it, write an arm for it, or install a policy. Its one handler is `try` ([ARITH-CHECKED](0013-ErrorHandling.md#arithmetic--arith-checked)).

| Operator | int, int | float, float |
| --- | --- | --- |
| `+ - *`, unary `-`, `abs` | MAY abort `Overflow` | total (IEEE) |
| `/`, `intDiv` | MAY abort `DivideByZero`, `Overflow` | MAY abort `DivideByZero` |
| `%` | MAY abort `RemainderByZero` | MAY abort `RemainderByZero` |

## `ArithFault` — [ARITH-EFFECT-OPS]

```osprey
error type ArithFault = { kind: ArithKind }
error type ArithKind = Overflow | DivideByZero | RemainderByZero
```

The operator fixes the kind, on every backend and operand type. The fault never carries its site, so two faults of the same kind in one `try` are equal; wrap each in its own `try` to tell them apart. The first fault from the left wins. Debug builds, and release builds with `--arith-trace`, record the last raise site beside the value for tools; the type is unchanged.

## Static discharge — [ARITH-EFFECT-DISCHARGE]

A fallible site puts `Arith` in the row, exactly like `perform`. Rows propagate through calls, lambdas and higher-order functions. Program entry, a `spawn` body and a C callback must have no `Arith` left.

```text
main.osp:3:4: `a / b` can fail with DivideByZero and nothing handles it. Write `try a / b` and handle the Result.
```

### Constant folding — [ARITH-EFFECT-CONST]

Constant integer expressions fold at compile time; a fold that overflows is a compile error. A file-scope initializer must fold.

## Floating-point results — [FLOAT-IEEE-RESULTS]

`float` is IEEE-754 binary64, with no fast-math. Infinity, NaN, signed zero and subnormals are values, not faults: `inf + -inf` is NaN, `-0.0 * 2.0` is `-0.0`, a NaN divisor is not zero. Float `/` by `±0.0` aborts `DivideByZero`; float `%` by `±0.0` aborts `RemainderByZero`, even with a NaN or infinite numerator. A nonzero `%` truncates toward zero with the dividend's sign. Mixed operands promote `int` to binary64. Comparisons follow [FLOAT-COMPARE](0004-TypeSystem.md#floating-point-comparison--float-compare).

## Total helpers — [ARITH-EFFECT-TOTAL-HELPERS]

`wrapAdd/Sub/Mul` (two's complement), `satAdd/Sub/Mul` (clamped) and `checkedAdd/Sub/Mul` (`Result<int, ArithFault>`) never abort and need no `try`.

## GPU kernels — [ARITH-DEVICE-RECOVERY]

A GPU combinator handles its kernel's `Arith`: `gpuMap(xs, f)` returns `Result<List<T>, ArithFault>` with no `Arith` in its row, identically on the device and the host. When several lanes fault, the `Failure` is the fault of the lowest failing index. `try` and `?:` inside a kernel mean what they mean on the host:

- each `try` and each lane keeps a thread-private fault word that records only the first fault;
- after a fault, every fallible operation returns at once with safe divisor `1`, and loops stop, so nothing runs on a made-up value;
- a lane faulting outside every `try` commits `index << 2 | kind` by 32-bit `atomic_min` into one dispatch word; dispatches run in chunks of at most `2^30 - 1` lanes, in order, stopping at the first faulted chunk.

A kernel's output buffer holds plain numbers; a `Result` is consumed inside the kernel. A user abort handled in a kernel carries a device scalar and has no `finally`. A kernel performs no `once` or `many` operation and no `div` code.
