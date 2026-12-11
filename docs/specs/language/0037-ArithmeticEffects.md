# Arithmetic Effects

**Status:** target design [ERR-MODEL-SEVEN], not implemented. Work and evidence: [error-model plan](../../plans/error-model.md).

## The guarantee — [ARITH-TOTAL]

Arithmetic adds `Arith` to the effect row unless proved total. The row propagates to a `try` or a GPU combinator boundary. An unhandled row is a compile error. Zero-divisor and `intDiv(MIN, -1)` guards branch before the faulting instruction. `MIN % -1` is `0`.

## The model — [ARITH-EFFECT]

`Arith` is a sealed effect with `control abort -> never` operations. User code handles it with [`try`](#try--arith-checked). GPU combinators handle it at the [kernel boundary](#gpu-kernels--arith-device-recovery).

| Operator | int, int | float, float |
| --- | --- | --- |
| `+ - *`, unary `-`, `abs` | MAY abort `Overflow` | total (IEEE) |
| `/` (answers `float`) | MAY abort `DivideByZero`, never `Overflow` ([`slash_never_overflows`](../../research/error-model-evidence/SpecConsistencyProofs.lean)) | MAY abort `DivideByZero` |
| `intDiv` | MAY abort `DivideByZero`, `Overflow` | — |
| `%` | MAY abort `RemainderByZero` | MAY abort `RemainderByZero` |

## `try` — [ARITH-CHECKED]

```osprey
let q = try a / b ?: 0                  // (try (a / b)) ?: 0
let ok = try n % d == 0 ?: false        // try covers the comparison
let r = try { let x = a * b; x + c }    // block form
```

```osprey
fn evenlyDivisible(total, parts) = try total % parts == 0 ?: false
fn quotient(total, parts) = try intDiv(total, parts)
fn price(a, b, c, d) = try a * b + intDiv(c, d) ?: 0
```

`evenlyDivisible(10, 0)` deliberately defaults to `false`; `quotient(10, 0)` is a `Failure` with `DivideByZero`, distinct from a quotient of zero. `price(5, 4, -5, 2)` is `18`, and any failed intermediate operation gives the fallback even when the final sum would fit. One `try` covers a formula of any size:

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
        Failure { error } => match error.kind {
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

`try e`, for `e : T ! Arith | E`, has type `Result<T, ArithFault> ! E`: it removes `Arith` and passes every other effect through. `try` is a keyword, desugared to the handler; it binds above `?:` and below every other binary operator, so `try a + b == c` parses as `try ((a + b) == c)`. Compare two `Result`s with `structuralEquals(try a + b, r)`, and parenthesize `try` as an operand (`x + (try y ?: 0)`). Python, TypeScript and Dart spell it `attempt(lambda: e)` / `attempt(() => e)`.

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

### `try … finally` — [ARITH-CHECKED-FINALLY]

`try { body } finally { cleanup }` desugars to the sealed `Arith` handler with a `finally => cleanup` clause ([EFFECTS-FINALIZATION](0017-AlgebraicEffects.md#finalization-effects-finalization)), so it adds no AST node. The cleanup runs exactly once, after the body's last step, whether the body returns, faults on `Arith` or aborts on another effect. An `Arith` fault becomes `Failure`; another effect's abort passes through. The cleanup obeys [EFFECTS-FINALLY-TOTAL](0017-AlgebraicEffects.md#finalization-effects-finalization).

```osprey
fn withConnection<T>(pool: Pool, work: fn(Conn) -> T ! Arith) -> Result<T, ArithFault> = {
    let conn = acquireConn(pool)
    try {
        work(conn)
    } finally {
        releaseConn(conn)
    }
}
```

Proved in [`TryFinallyProofs.lean`](../../research/error-model-evidence/TryFinallyProofs.lean) (`cleanup_exactly_once`, `cleanup_runs_last`, `arith_answers_failure`, `other_abort_passes_through`, `no_finally_is_plain_try`).

### Negated Literals — [ARITH-NEG-LITERAL]

`-1` folds to an `int` literal and `-1.5` to a `float` literal at parse time. `-(-9223372036854775808)` overflows like any other negation.

## `ArithFault` — [ARITH-EFFECT-OPS]

```osprey
type ArithFault = { kind: ArithKind }
type ArithKind = Overflow | DivideByZero | RemainderByZero
```

The operator fixes the kind, on every backend and operand type. The fault never carries its site, so two faults of the same kind in one `try` are equal ([`same_kind_faults_equal`](../../research/error-model-evidence/SpecConsistencyProofs.lean)); wrap each in its own `try` to tell them apart. The first fault from the left wins. Debug builds, and release builds with `--arith-trace`, record the last raise site beside the value for tools; the type is unchanged.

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

```osprey
fn djb2(bytes: List<int>) -> int =
    foldList(bytes, 5381, fn(h, b) => wrapAdd(wrapMul(h, 33), b))      // no Arith

fn mixSample(left: int16, right: int16) -> int16 =
    satAdd(left, right)                                                // clamps
```

## GPU kernels — [ARITH-DEVICE-RECOVERY]

A GPU combinator handles its kernel's `Arith` at the boundary defined by [GPU-KERNEL-FAILURE](../runtime/0034-GPUComputation.md#kernel-failures--gpu-kernel-failure). The lowest failing index determines the fault. Inside a kernel, `try` and `?:` have their usual meaning.

- each `try` and each lane keeps a thread-private fault word that records only the first fault;
- after a fault, every fallible operation returns at once with safe divisor `1`, and loops stop, so nothing runs on a made-up value;
- a lane faulting outside every `try` commits `index << 2 | kind` by 32-bit `atomic_min` into one dispatch word; dispatches run in chunks of at most `2^30 - 1` lanes, in order, stopping at the first faulted chunk.

A kernel's output buffer holds plain numbers; a `Result` is consumed inside the kernel. A user abort handled in a kernel carries a device scalar and has no `finally`. A kernel performs no `once` or `many` operation and no `div` code.

```osprey
fn notional(prices: GpuBuffer<int>, shares: GpuBuffer<int>) =
    gpuZipWith(prices, shares, fn(p, s) => try (p * s) ?: 0)   // Result<GpuBuffer<int>, GpuKernelError>

// A lane fault outside every `try` becomes the combinator's Failure; the lowest lane wins.
fn strictScale(xs: GpuBuffer<int>, factor: int, denom: int) =
    gpuMap(xs, fn(x) => intDiv(x * factor, denom))        // Result<GpuBuffer<int>, GpuKernelError>
```

| Kernel workload | Result |
| --- | --- |
| `intDiv(10, 1 + MAX)` | `Overflow` from evaluating the divisor |
| `try (10 % 0) ?: 42` | `42`, handled in the lane |
| Lane 0 divides by zero while lane 1 overflows | `DivideByZero`, whatever the completion order |
| A fault at the boundary between two dispatch chunks | The lowest failing index |
