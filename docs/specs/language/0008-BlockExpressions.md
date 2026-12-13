# Block Expressions

A block evaluates local bindings and expressions in order, then yields its
trailing expression. Default delimits a block with braces; ML uses an indented
layout block. Both lower to `Expr::Block { statements, value }`.

```ebnf
block ::= "{" statement* expression? "}"
```

```osprey
let result = {
    let x = 10
    let y = 20
    x + y
}
```

```osprey-ml
result =
    x = 10
    y = 20
    x + y
```

## Evaluation and scope [BLOCK-SCOPE]

- Statements run from top to bottom.
- The trailing expression can use bindings introduced earlier in the block.
- Each block has a child lexical scope. An inner binding may shadow an outer
  binding; leaving the inner block restores the outer binding.
- A binding introduced in a block is not visible after that block ends.
- An outer binding remains readable inside nested blocks.
- An initializer reads the enclosing binding until the new binding is initialized. Shadowing applies equally to immutable values, shared mutable cells, concrete lambdas and generic function aliases. Leaving a block restores the enclosing binding's storage and callable identity; an escaping closure retains the binding it captured.

The existing `block_statements_basic` Default/ML regression twins assert these rules for nested cells, immutable bindings over cells, concrete lambdas, generic aliases escaping function values and the independent representation of a binding shadowing a `Result`. The debugger observes the same initialization boundary ([DEBUGGER-BINDING-LIFETIME](../compiler/DebugArtifacts.md#binding-lifetime-debugger-binding-lifetime)).

```osprey
let x = 100
let result = {
    let x = 50
    let inner = {
        let x = 25
        x
    }
    x + inner
}
// result is 75; the outer x remains 100
```

## Result value

A block with a trailing expression has that expression's type and value. A
block without one yields `Unit`.

## Discarded values [BLOCK-DISCARD]

A statement in a block, lambda or file scope must have type `Unit`.
**[ERROR-RESULT-DISCARD]** A discarded `Result`, bare or through `let _ =`, is a
compile error, as in v0.40.2: `_` cannot consent to losing the error channel.

```
This `Result` is thrown away, so its error is never checked. Handle it with `match` or `?:`.
```

**[ERR-LINT-UNUSED]** One lint (`allow`, `warn` or `deny` as in [LINT-LEVELS](0026-DocumentationComments.md#lint-levels-lint-levels), default `warn` ([`unused_result_binding_warns`](../../../src/toolchain/benchmarks/proof/error-model/SpecConsistencyProofs.lean))) reports an unused `Result` binding or
parameter, and an unused `Error` payload binding.
For other known types, report a compile error at the statement:

```
a `int` value cannot be discarded; bind it with `let _ =` if that is deliberate, or remove the statement
```

### Discarding on purpose

Bind to `_` when a value genuinely has no use at the call site. The binding is
the author saying the loss is intended. It drops any value except a `Result`:

```osprey
fn record(sale) ![Db] = {
    let _ = perform Db.record(sale)
    print("recorded")
}
```

```osprey-ml
record sale =
    _ = perform Db.record sale
    print "recorded"
```

The check runs against the final substitution, so a type still open where the
statement is written is judged at the type it eventually resolved to. A type
variable that never resolves is accepted: nothing proves it is not `Unit`.

## Flat binding with `use` [BLOCK-USE]

Fallible steps run one after another. Without help, each step nests inside the
callback of the one before it, and the code drifts right with a run of closing
brackets. A `use` statement keeps such code flat: it hands **the rest of its
block** to a call as that call's last argument, a callback.

```osprey
fn order(id) = {
    use customer <- andThen(findCustomer(id))
    use _ <- andThen(checkCredit(customer))
    use invoice <- andThen(bill(customer))
    Success { value: invoice.total }
}
```

```osprey-ml
order id =
    use customer <- andThen (findCustomer id)
    use _ <- andThen (checkCredit customer)
    use invoice <- andThen (bill customer)
    Success(value = invoice.total)
```

`use p <- f(a, b)` is sugar for `f(a, b, fn(p) => <rest of the block>)`, and the
ML `use p <- f (a, b)` for `f (a, b, \p => <rest>)`. The parser does the whole
rewrite: the checker and code generator see only the ordinary call and lambda,
so the IR is byte-identical to the nested form written by hand.

- `use _ <- f(...)` is a guard step: its value is discarded.
- `use <- f(...)` passes a zero-argument callback, such as a resource or handler
  scope: `use <- withLock(lock)` or `use <- outer()` (`outer(fn() => <rest>)`).
- `use a, b <- f(...)` passes a callback with two parameters.
- A `use` works in any block: a function body, a match arm, a handler arm or a
  lambda.

`use` is a keyword in both flavors, so it is no longer a valid name for a
variable, parameter or function. A method may still be called `use`:
`app.use(log)` is a method call.

### Sequencing Results — [BLOCK-USE-RESULT]

`andThen(r, next)` passes a `Success` value on and returns a `Error` unchanged, so `use x <- andThen(step())` keeps a chain flat. `mapError(r, f)` maps the error to another type. For many steps, a user abort effect with `orFail(r)` gives flat `let a = orFail(stepA())` lines under one handler whose return clause builds the `Result`.

```osprey
type OrderError =
    InvalidQty { qty: int }
  | InsufficientFunds { shortfall: int }
  | PricingFault { fault: ArithFault }
  | InventoryTimeout

effect OrderAbort { control abort fail: fn(OrderError) -> never }

fn orFail<T>(r: Result<T, OrderError>) -> T ! OrderAbort = match r {
    Success { value } => value
    Error { message: error } => perform OrderAbort.fail(error)
}

fn placeOrder(qty: int, unitCents: int, balance: int) -> Result<int, OrderError> = {
    handle OrderAbort {
        fail err => Error { message: err }
        return total => Success { value: total }
    }
    let validQty = orFail(validateQty(qty))
    let total    = orFail(mapError(try (validQty * unitCents), fn(f) => PricingFault { fault: f }))
    orFail(debit(balance, total))
}
```

### Rejections [BLOCK-USE-REJECT]

Each is a compile error that names the fix:

- a `use` on the last line of its block, which leaves the callback no body;
- a `use` outside any block, such as at the top of a file;
- a right-hand side that is not a call, such as `use x <- 42` or bare `use <- outer` (write `use <- outer()`);
- a callee that passes its callback a different number of values than the
  `use` binds: "`andThen` passes 1 value to its callback, but this callback takes
  2". The same message reports a written lambda of the wrong arity.

Lowering equivalence, argument order, call-RHS rejection and exact-once scoped cleanup are proved in [`MultiDeferredAndUseProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/MultiDeferredAndUseProofs.lean) (`use_zero_arg_call_lowers_to_unary_callback`, `use_bare_ident_rejected`, `use_scope_matches_explicit_call`, `use_resource_releases_exactly_once`).

### Lexing [LEX-USE-ARROW]

`<-` is one token only after `use` and its binders. Everywhere else it is still
`<` followed by `-`, so `x<-1` compares `x` with `-1` exactly as before.
