# Error Handling

**Status:** target design [ERR-MODEL-SEVEN], not implemented. Work and evidence: [error-model plan](../../plans/error-model.md).

A failure is a value of `Result<T, E>` or an abort of a typed effect in the function's row. Nothing throws, panics or exits, in any flavor; an unhandled failure is a compile error. Examples show the Default flavor.

## `Result<T, E>` — [ERR-RESULT]

```osprey
type Result<T, E> = Success { value: T } | Failure { error: E }
```

- **`E` is any type**: a `string`, a record, a union, another `Result`.
- **[ERR-PAYLOAD]** Matching `Failure { error }` binds the exact value the producer built, on every backend and memory mode.
- A `Result` is never unwrapped implicitly and has no `unwrap`. It is consumed only by `match`, `?:`, `orDefault`, `discardError`, `andThen`, `mapError` or `orFail`.

### Formatting — [ERR-RESULT-FORMAT]

A `Result` prints as `Success(<value>)` or `Failure(<error>)`, each side rendered at its own type. It is printable when both `T` and `E` are.

## Handling a failure — [ERR-MATCH]

Match payloads use ordinary exhaustiveness. At each position where an arm names a Result constructor, every reachable failure must match `Failure` with an explicit `error` field. A wildcard, binding, omitted field, rest pattern or or-pattern alternative that covers such a failure is a compile error.

```osprey
type LoadError = Arith { fault: ArithFault } | Parse { at: int }

match load(path) {
    Success { value } => value
    Failure { error: Arith { fault: _ } } => 0
    Failure { error: Parse { at } } => at
}
```

The check reads lowered patterns in every flavor and skips type variables. A match can bind and forward a whole Result without inspecting it.

**Open:** inside `Failure { error: … }` a `_` arm may still cover cases of `E`, so a consumer can ignore one. We want an elegant way to remove that without a special error-type keyword.

**[ERR-LINT-UNUSED] [ERROR-RESULT-DISCARD]** One lint (`allow`, `warn` or `error`, default `warn`) reports an unused `Failure` payload binding or an unused `Result` binding, parameter or statement.

## Dropping a failure on purpose — [ERR-DROP]

| Form | Meaning |
| --- | --- |
| `r ?: d` | `match r { Success { value } => value; Failure { error: _ } => d }`; `d` evaluates only on failure |
| `orDefault(r, d)` | same, `d` evaluated first |
| `discardError(r)` | `Option<T>` |

TypeScript spells `?:` as `unwrapOr` and Python spells it `unwrap_or`.

## Sequencing — [BLOCK-USE-RESULT]

`andThen(r, next)` passes a `Success` value on and returns a `Failure` unchanged. `use x <- andThen(step())` keeps a chain flat ([BLOCK-USE](0008-BlockExpressions.md#flat-binding-with-use-block-use)). `mapError(r, f)` maps the error to another type. For many steps, a user abort effect with `orFail(r)` gives flat `let a = orFail(stepA())` lines under one handler whose return clause builds the `Result`.

## Arithmetic — [ARITH-CHECKED]

Integer `+ - *`, unary `-`, `abs`, `/`, `%` and `intDiv` perform the sealed `Arith` abort on a fault ([Arithmetic Effects](0037-ArithmeticEffects.md)). `try` turns it into a `Result`:

```osprey
let q = try a / b ?: 0                  // (try (a / b)) ?: 0
let ok = try n % d == 0 ?: false        // try covers the comparison
let r = try { let x = a * b; x + c }    // block form
```

`try e`, for `e : T ! Arith | E`, has type `Result<T, ArithFault> ! E`: it removes `Arith` and passes every other effect through. `try` is a keyword, desugared to the handler; it binds above `?:` and below every other binary operator. Comparing the `Result` itself needs parentheses: `(try a + b) == r`. As an operand it needs parentheses: `x + (try y ?: 0)`. Python, TypeScript and Dart spell it `attempt(lambda: e)` / `attempt(() => e)`.

| Operator | int, int | float, float | int, float / float, int |
| --- | --- | --- | --- |
| `+ - *` | `int` | `float` | `float` (int promoted) |
| `/` | `float` | `float` | `float` |
| `%` | `int` | `float` | `float` (int promoted) |

Total helpers (`wrapAdd`, `satAdd`, `checkedAdd` and siblings) need no `try`.

### Negated Literals — [ARITH-NEG-LITERAL]

`-1` folds to an `int` literal and `-1.5` to a `float` literal at parse time. `-(-9223372036854775808)` overflows like any other negation.

## Fibers and C callbacks — [ERR-FIBER]

No abort, `once` or `many` operation crosses `spawn` or a C callback: the body handles every effect it performs. A fiber that can fault is `Fiber<Result<T, ArithFault>>`:

```osprey
fn spawnTry(w) = spawn try w()
let results = map(workers, spawnTry) |> map(fn(f) => await(f))
```

Deadlines and divergence: [Fibers](0011-LightweightFibersAndConcurrency.md#deadlines-and-divergence-err-deadline).
