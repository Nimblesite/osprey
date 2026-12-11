---
mlTwins: manual
layout: page
title: "Error handling"
description: "Ergonomic error handling in Osprey: explicit Result values, flat chains with use, one-line defaults with ?:, safe math with try, and guaranteed cleanup with finally."
permalink: /docs/error-handling/
tags: [error-handling, result, try, use]
---

**Osprey has no panics, no `null`, and no hidden exceptions.** When an operation can fail, it returns a `Result`, and the compiler checks that you handle it. You get the safety of explicit errors without nested `if` blocks or boilerplate.

> **Rollout note.** `Result`, `?:`, and `use` work in the current `0.39.2` release (which spells failures `Error { message }` and checks integer arithmetic per region). Typed `Failure { error }` payloads, `Option<T>`, `try` / `finally`, and fiber deadlines are in progress for the next release ([feature status](/status/)).

## Flat pipelines with `use` and `?:`

Chain fallible steps without nesting. `use x <- andThen(...)` passes the rest of the block to the next step and stops on the first failure. When a default value is all you need, `?:` handles the failure inline.

```osprey
type Customer = { name: string, credit: int }

fn findCustomer(id) = match id {
    1 => Success { value: Customer { name: "Ada", credit: 500 } }
    2 => Success { value: Customer { name: "Bob", credit: 50 } }
    _ => Error { message: "no customer ${id}" }
}

fn checkCredit(c, amount) =
    if c.credit >= amount { Success { value: c } }
    else { Error { message: "${c.name} needs ${amount}, has ${c.credit}" } }

fn charge(id, amount) = {
    use customer <- andThen(findCustomer(id))
    use _ <- andThen(checkCredit(customer, amount))
    Success { value: "charged ${customer.name} ${amount}" }
}

fn describe(result) = match result {
    Success { value } => value
    Error { message } => "declined: ${message}"
}

print("${describe(charge(1, 120))}\n${describe(charge(2, 120))}\n${charge(3, 120) ?: "fallback"}")
```

```osprey-ml
type Customer =
    name : string
    credit : int

findCustomer id = match id
    1 => Success(value = Customer(name = "Ada", credit = 500))
    2 => Success(value = Customer(name = "Bob", credit = 50))
    _ => Error(message = "no customer ${id}")

checkCredit (c, amount) = match c.credit >= amount
    true => Success(value = c)
    false => Error(message = "${c.name} needs ${amount}, has ${c.credit}")

charge (id, amount) =
    use customer <- andThen (findCustomer id)
    use _ <- andThen (checkCredit (customer, amount))
    Success(value = "charged ${customer.name} ${amount}")

describe result = match result
    Success value => value
    Error message => "declined: ${message}"

print "${describe (charge (1, 120))}\n${describe (charge (2, 120))}\n${charge (3, 120) ?: "fallback"}"
```

```text
charged Ada 120
declined: Bob needs 120, has 50
fallback
```

The same `use <-` form works for resource cleanup (`use <- withLock(lock)`): no extra indentation, and zero runtime overhead.

## Safe math with `try`

Integer overflow and division by zero never crash or wrap silently. In the new error model (rolling out now), you write normal formulas and wrap the boundary in one `try` instead of checking every operator by hand:

```osprey
// One-line fallback:
fn evenlyDivisible(total, parts) = try total % parts == 0 ?: false
fn price(a, b, c, d) = try a * b + intDiv(c, d) ?: 0

// Inspect the exact fault across a whole calculation:
fn settleLedger(entries: List<int>, feeBps: int) = {
    let gross = foldList(entries, 0, fn(acc, x) => acc + x)
    let fee   = intDiv(gross * feeBps, 10000)
    gross - fee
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

// Cleanup that always runs once, on success or fault:
let summary = try { work(conn) } finally { close(conn) }
```

In Python, TypeScript and Dart flavors, `try` is spelled `attempt(lambda: ...)` / `attempt(() => ...)`. When wraparound or clamping is intentional (hashes, audio), `wrapAdd` and `satAdd` need no `try`.

## Why this makes code easier

- **Typed failures, not just strings.** `Failure { error }` carries your own union or record type; adding a new error case flags every `match` that inspects it. Missing values use `Option<T>` (`Some` / `None`), separate from errors.
- **No `unwrap()` crashes.** The compiler rejects forgotten or uninspected `Result` values before the program runs.
- **Scoped cleanup and timeouts.** `finally` releases resources once on every exit, and `spawn(deadline: ms)` turns expired background work into a typed `DeadlineExceeded` failure instead of a hang.
- **Effortless failure testing.** Plug a fake disk, network or clock into your tests to exercise rollbacks and outages without a mocking framework ([testing](/docs/testing/)).

## See also

[Effects and handlers](/docs/effects/) · [Testing](/docs/testing/) · [Feature status](/status/) · [Type system spec](/spec/0004-typesystem/#resultt-e--err-result) · [Arithmetic spec](/spec/0037-arithmeticeffects/)
