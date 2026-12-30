# Arithmetic Effects

**Status:** implemented since v0.41.0 [ERR-MODEL-SEVEN]. Remaining performance work: [error-model plan](../../plans/safety/error-model.md).

## The guarantee — [ARITH-TOTAL]

Arithmetic adds `Arith` to the effect row unless proved total. The row propagates to a `try` or a GPU combinator boundary. An unhandled row is a compile error. Zero-divisor and `intDiv(MIN, -1)` guards branch before the faulting instruction. `MIN % -1` is `0`.

## The model — [ARITH-EFFECT]

`Arith` is a sealed effect with `control abort -> never` operations. User code handles it with [`try`](#try--arith-checked). GPU combinators handle it at the [kernel boundary](#gpu-kernels--arith-device-recovery).

| Operator | int, int | float, float |
| --- | --- | --- |
| `+ - *`, unary `-`, `abs` | MAY abort `Overflow` | total (IEEE) |
| `/` (answers `float`) | MAY abort `DivideByZero`, never `Overflow` | MAY abort `DivideByZero` |
| `intDiv` | MAY abort `DivideByZero`, `Overflow` | — |
| `%` | MAY abort `RemainderByZero` | MAY abort `RemainderByZero` |

### Integer operations — [ARITH-CHECKED-MATH]

The compiler has one definition of each integer operation at each width, signed and unsigned: `checked_math.lean` in `osprey-codegen`. The build [writes its LLVM IR](../tooling/MathToCode.md#llvm-target-math-code-llvm), and every lowering of `+`, `-`, `*`, `intDiv`, `%`, unary `-` and the checked helpers calls it. The rule: for every pair of operands, a fault is reported exactly when the answer does not fit or the divisor is zero, and the answer is exact otherwise. For a divisor written as a number, `divisor_math.lean` decides which fault branch is left out: one that cannot happen for any dividend. On wasm32 a program carries its own 128-bit multiplication from `wide_math.lean`, because LLVM turns `a * b / a == b` into one.

Which operation answers which operator, and the branch on its fault, are written by hand and tested.

#### Inlined before anything else — [ARITH-CHECKED-INLINE-FIRST]

An optimised native build runs clang twice on the emitted IR. The first run only puts the `alwaysinline` operations into their callers. The second optimises. In one run LLVM weighs a caller while the call still stands in it, and leaves out inlining that it otherwise does: `tak` ran 19% more instructions. `osprey --llvm` prints the IR from before both runs.

## `try` — [ARITH-CHECKED]

```osprey
let q = try a / b ?: 0                            // (try (a / b)) ?: 0
let ok = try n % d == 0 ?: false                  // try covers the comparison
let s = try { work(conn) } finally { close(conn) } // sealed Arith handler with finally
let r = try {                                     // block form
    let x = a * b
    x + c
}
```

```osprey
fn evenlyDivisible(total, parts) = try total % parts == 0 ?: false
fn quotient(total, parts) = try intDiv(total, parts)
fn price(a, b, c, d) = try a * b + intDiv(c, d) ?: 0
```

`evenlyDivisible(10, 0)` deliberately defaults to `false`; `quotient(10, 0)` is a `Error` with `DivideByZero`, distinct from a quotient of zero. `price(5, 4, -5, 2)` is `18`, and any failed intermediate operation gives the fallback even when the final sum would fit. One `try` covers a formula of any size:

```osprey
fn monster(a, b, c, d, e, f) =
    intDiv(((a * b + c) * (d - e)) % (f + intDiv(a, b - c)),
           (a + b * (c - d)) + (e % f))

fn safeMonster(a, b, c, d, e, f) = try monster(a, b, c, d, e, f) ?: 0
```

Matching the fault, and recovering locally inside an outer `try`:

```osprey
fn settleLedger(entries: List<int>, feeBps: int) = {
    let gross = foldList(entries, 0, fn(acc, x) => acc + x)
    let fee   = intDiv(gross * feeBps, 10000)
    gross - fee                                              // int ! Arith
}

fn reportSettlement(entries: List<int>, feeBps: int) =
    match try settleLedger(entries, feeBps) {
        Success { value } => "settled ${value} cents"
        Error { message: error } => match error.kind {
            Overflow        => "rejected: ledger overflow"
            DivideByZero    => "rejected: zero divisor"
            RemainderByZero => "rejected: zero modulus"
        }
    }

// The inner `?: 1` replaces a bad divisor locally; the outer `try` still catches the rest.
fn cellRatio(total: int, width: int, row: int, col: int) =
    try intDiv(
        try intDiv(total, row) ?: 1,
        try (col % (try intDiv(width, row - col) ?: col)) ?: 1)
```

`try e`, for `e : T ! Arith | E`, has type `Result<T, ArithFault> ! E`: it removes `Arith` and passes every other effect through. `try` is a keyword, desugared to the handler; it binds above `?:` and below every other binary operator, so `try a + b == c` parses as `try ((a + b) == c)`. Compare two `Result`s with `structuralEquals(try a + b, r)`, and parenthesize `try` as an operand (`x + (try y ?: 0)`). In Default, `try { body } finally { cleanup }` — and the equivalent indented `try` / `finally` blocks in ML — desugar to the sealed `Arith` handler with its `finally` clause under [EFFECTS-FINALIZATION](0017-AlgebraicEffects.md#finalization-effects-finalization). Python, TypeScript and Dart spell checked arithmetic `attempt(lambda: e)` / `attempt(() => e)`.

```osprey
fn spread(a, b, c, d) = try intDiv(a * b + c, d - a) % (b + c) ?: 0
```

```osprey-ml
spread (a, b, c, d) = try intDiv (a * b + c, d - a) % (b + c) ?: 0
```

```python
# osprey: flavor=python
def spread(a, b, c, d):
    return unwrap_or(attempt(lambda: intDiv(a * b + c, d - a) % (b + c)), 0)
```

```typescript
const spread = (a: int, b: int, c: int, d: int) =>
  unwrapOr(attempt(() => intDiv(a * b + c, d - a) % (b + c)), 0);
```

| Operator | int, int | float, float | int, float / float, int |
| --- | --- | --- | --- |
| `+ - *` | `int` | `float` | `float` (int promoted) |
| `/` | `float` | `float` | `float` |
| `%` | `int` | `float` | `float` (int promoted) |

### Negated Literals — [ARITH-NEG-LITERAL]

`-1` folds to an `int` literal and `-1.5` to a `float` literal at parse time. `-(-9223372036854775808)` overflows like any other negation.

A sign and its digits are read together: a number is accepted exactly when an `int` holds it. The digits `9223372036854775808` are therefore a number only under a minus sign.

## `ArithFault` — [ARITH-EFFECT-OPS]

```osprey
type ArithFault = { kind: ArithKind }
type ArithKind = Overflow | DivideByZero | RemainderByZero
```

The operator fixes the kind, on every backend and operand type. The fault never carries its site, so two faults of the same kind in one `try` are equal; wrap each in its own `try` to tell them apart. The first fault from the left wins. Debug builds, and release builds with `--arith-trace`, record the last raise site beside the value for tools; the type is unchanged.

## Static discharge — [ARITH-EFFECT-DISCHARGE]

A fallible site puts `Arith` in the row, exactly like `perform`. Rows propagate through calls, lambdas and higher-order functions. Program entry, a `spawn` body, a C callback and a function that a library exports to C ([IOS-HOST-ABI](../compiler/iOSCodegen.md#c-function-boundary-ios-host-abi)) must have no `Arith` left.

```text
main.osp:3:4: Nothing handles `Arith.divideByZero` at program entry. Wrap the arithmetic in `try` (or `attempt(() => ...)`) and handle the `Result`.
app.osp:1:3: target `android-arm64` C ABI: Nothing handles `Arith.overflow` at library export `increment`. Wrap the arithmetic in `try` (or `attempt(() => ...)`) and handle the `Result`.
```

### Constant folding — [ARITH-EFFECT-CONST]

Constant integer expressions fold at compile time; a fold that overflows is a compile error. A file-scope initializer must fold.

## Floating-point results — [FLOAT-IEEE-RESULTS]

`float` is IEEE-754 binary64, with no fast-math. Infinity, NaN, signed zero and subnormals are values, not faults: `inf + -inf` is NaN, `-0.0 * 2.0` is `-0.0`, a NaN divisor is not zero. Float `/` by `±0.0` aborts `DivideByZero`; float `%` by `±0.0` aborts `RemainderByZero`, even with a NaN or infinite numerator. A nonzero `%` truncates toward zero with the dividend's sign. Mixed operands promote `int` to binary64. Comparisons follow [FLOAT-COMPARE](0004-TypeSystem.md#floating-point-comparison--float-compare).

## Total helpers — [ARITH-EFFECT-TOTAL-HELPERS]

`wrapAdd/Sub/Mul` (two's complement), `satAdd/Sub/Mul` (clamped) and `checkedAdd/Sub/Mul` (`Result<int, ArithFault>`) never abort and need no `try`.

```osprey
fn djb2(bytes: List<int>) -> int =
    foldList(bytes, 5381, fn(h, b) => wrapAdd(wrapMul(h, 33), b))      // no Arith

fn mixSample(left: int16, right: int16) -> int16 =
    satAdd(left, right)                                                // clamps
```

## GPU kernels — [ARITH-DEVICE-RECOVERY]

A GPU combinator handles its kernel's `Arith` and returns `Result<_, ArithFault> ! GpuBackend` ([GPU-KERNEL-FAILURE](../runtime/0034-GPUComputation.md#kernel-failures--gpu-kernel-failure)); backend/allocation failures abort through `GpuBackend.fail` across `try` to the selecting handler. The lowest failing index determines the arithmetic fault. Inside a kernel, `try` and `?:` have their usual meaning.

- each `try` and each lane keeps a thread-private fault word that records only the first fault;
- after a fault, every fallible operation returns at once with safe divisor `1`, and loops stop, so nothing runs on a made-up value;
- a lane faulting outside every `try` commits `index << 2 | kind` by 32-bit `atomic_min` into one dispatch word; dispatches run in chunks of at most `2^30 - 1` lanes, in order, stopping at the first faulted chunk.

A kernel's output buffer holds plain numbers; a `Result` is consumed inside the kernel. A user abort handled in a kernel carries a device scalar and has no `finally`. A kernel performs no `once` operation and no `div` code.

```osprey
fn notional(prices: GpuBuffer<int>, shares: GpuBuffer<int>) =
    gpuZipWith(prices, shares, fn(p, s) => try (p * s) ?: 0)   // Result<GpuBuffer<int>, ArithFault> ! GpuBackend

// A lane fault outside every `try` becomes the combinator's Error; the lowest lane wins.
fn strictScale(xs: GpuBuffer<int>, factor: int, denom: int) =
    gpuMap(xs, fn(x) => intDiv(x * factor, denom))             // Result<GpuBuffer<int>, ArithFault> ! GpuBackend
```

| Kernel workload | Result |
| --- | --- |
| `intDiv(10, 1 + MAX)` | `Overflow` from evaluating the divisor |
| `try (10 % 0) ?: 42` | `42`, handled in the lane |
| Lane 0 divides by zero while lane 1 overflows | `DivideByZero`, whatever the completion order |
| A fault at the boundary between two dispatch chunks | The lowest failing index |
