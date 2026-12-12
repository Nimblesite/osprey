---
mlTwins: manual
layout: page
title: "Error handling"
description: "Ergonomic error handling in Osprey: explicit Result values, flat chains with use, one-line defaults with ?:, safe math with try, and guaranteed cleanup with finally."
permalink: /docs/error-handling/
tags: [error-handling, result, try, use]
---

`Result<T, E>` carries `Success { value }` or `Failure { error }`. Match both outcomes, forward the whole result to a caller, or choose a fallback with `?:`.

## Flat pipelines with `use` and `?:`

Chain fallible steps without nesting. `use x <- andThen(...)` passes the rest of the block to the next step and stops on the first failure. When a default value is all you need, `?:` handles the failure inline.

```osprey
type Customer = { name: string, credit: int }

fn findCustomer(id) = match id {
    1 => Success { value: Customer { name: "Ada", credit: 500 } }
    2 => Success { value: Customer { name: "Bob", credit: 50 } }
    _ => Failure { error: "no customer ${id}" }
}

fn checkCredit(c, amount) =
    if c.credit >= amount { Success { value: c } }
    else { Failure { error: "${c.name} needs ${amount}, has ${c.credit}" } }

fn charge(id, amount) = {
    use customer <- andThen(findCustomer(id))
    use _ <- andThen(checkCredit(customer, amount))
    Success { value: "charged ${customer.name} ${amount}" }
}

fn describe(result) = match result {
    Success { value } => value
    Failure { error } => "declined: ${error}"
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
    _ => Failure(error = "no customer ${id}")

checkCredit (c, amount) = match c.credit >= amount
    true => Success(value = c)
    false => Failure(error = "${c.name} needs ${amount}, has ${c.credit}")

charge (id, amount) =
    use customer <- andThen (findCustomer id)
    use _ <- andThen (checkCredit (customer, amount))
    Success(value = "charged ${customer.name} ${amount}")

describe result = match result
    Success value => value
    Failure error => "declined: ${error}"

print "${describe (charge (1, 120))}\n${describe (charge (2, 120))}\n${charge (3, 120) ?: "fallback"}"
```

```text
charged Ada 120
declined: Bob needs 120, has 50
fallback
```

The same `use <-` form works for resource cleanup (`use <- withLock(lock)`): no extra indentation, and zero runtime overhead.

## Safe math with `try`

`try` evaluates an expression and returns `Result<T, ArithFault>`. Evaluation stops at the first arithmetic fault.

```osprey
// One-line fallback:
fn evenlyDivisible(total, parts) = try total % parts == 0 ?: false
fn price(a, b, c, d) = try a * b + intDiv(c, d) ?: 0

// Inspect the exact fault across a whole calculation:
fn settleLedger(entries, feeBps) = {
    let gross = foldList(entries, 0, fn(acc, x) => acc + x)
    let fee   = intDiv(gross * feeBps, 10000)
    gross - fee
}

fn reportSettlement(entries, feeBps) =
    match try settleLedger(entries, feeBps) {
        Success { value } => "settled ${value} cents"
        Failure { error } => match error.kind {
            Overflow        => "rejected: ledger overflow"
            DivideByZero    => "rejected: zero divisor"
            RemainderByZero => "rejected: zero modulus"
        }
    }

// The cleanup runs once on either path.
fn auditedProduct(a, b) = try { a * b } finally { print("calculation finished") }
```

In Python and TypeScript, write `attempt(lambda: ...)` or `attempt(() => ...)`, respectively. Use `wrapAdd` for intentional wraparound and `satAdd` for clamping.

## Typed failures and cleanup

- Match the cases of a failure union explicitly when you inspect its cases. Use `Option<T>` (`Some` or `None`) for an optional value.
- `finally` runs once on exit. Awaiting a worker started with `spawn(deadline: ms)` yields a typed `DeadlineExceeded` failure if its deadline expires.
- Use a test handler for disk, network or clock operations to exercise rollback and outage paths. See the [testing guide](/docs/testing/).

## See also

[Effects and handlers](/docs/effects/) · [Testing](/docs/testing/) · [Feature status](/status/) · [Type system spec](/spec/0004-typesystem/#resultt-e--err-result) · [Arithmetic spec](/spec/0037-arithmeticeffects/)
