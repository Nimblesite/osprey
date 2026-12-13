---
mlTwins: manual
layout: page
video: error-handling
eleventyComputed:
  title: "{{ (video | video).name }}"
description: "Learn error handling in Osprey with runnable code. Match a Result, stop work with a typed handler, or resume a continuation with a missing value and carry on."
permalink: /docs/error-handling/
tags: [error-handling, result, try, use, handlers, video]
---

{% from "native-capture.njk" import capture %}

**When a function fails, who decides what happens next?** In Osprey, the function’s type tells you where to look.

- **Return a `Result`** to let the caller decide. It holds either a value or an error. The compiler checks that a `match` covers both outcomes.
- **Stop at a handler** when the work can’t continue. The function signals an effect, a request for help. A handler answers it by ending the operation, much like catching an exception.
- **Resume the work** when the handler can supply a missing value. A resumable operation picks up where it paused. The remaining work is the **continuation**.

{% videoPlayer video %}

## What happens after an exception?

Consider a badge printer at a conference. An attendee leaves their name blank. The registration desk needs to stop and ask for a name, but the designer wants to preview the badge with “Guest” in its place.

In [Python](https://docs.python.org/3/tutorial/errors.html#handling-exceptions), raising an exception skips the remaining lines of the `try` block. Run this with an empty name and you’ll see `Missing name`. The greeting never prints.

```python
name = ""
try:
    if not name:
        raise ValueError("Missing name")
    print(f"Hello, {name}!")
except ValueError as error:
    print(error)
```

A Python function’s return type doesn’t tell you which exceptions it might raise. In Osprey, `Result<T, E>` names the success and error types. An effect after `!` names a request the caller must handle or pass along. The compiler rejects a program that leaves the request unhandled at entry.

Run each Osprey example separately. Save a block as `badge.osp` and run `osprey badge.osp --run` with the [native compiler](/docs/installation/). The examples use the development compiler’s error model.

## Return a Result and match both cases

Use `Result<T, E>` when the caller should decide what to do. The first type is the value on success. The second is the error on failure. Here both are strings, so the constructor tells them apart. The example spells out the return type for clarity. Osprey can infer it.

```osprey
fn checkName(name) -> Result<string, string> =
    if name == "" { Failure { error: "Missing name" } }
    else { Success { value: name } }

fn badge(name) = match checkName(name) {
    Success { value } => "Hello, ${value}!"
    Failure { error } => error
}

print("${badge("Ada")}\n${badge("")}")
```

```text
Hello, Ada!
Missing name
```

**Try deleting the `Failure` line.** The compiler reports “This match on `Result` has no arm for Failure.” That check catches a missing path before anyone tries to print a badge. You can also pass the entire result to another function.

If you only need a default, `checkName(name) ?: "Guest"` is enough. It discards the reason for failure. Keep the `match` when a user needs to see that reason.

## Stop at a handler with control abort

The registration desk must stop before it formats a greeting. Declare a named operation with `control abort`. Its return type is `never` because execution cannot return to the line that performed it.

```osprey
effect Registration {
    control abort stop: fn(string) -> never
}

fn strict(name) !Registration =
    if name == "" {
        perform Registration.stop("Missing name")
    } else { "Hello, ${name}!" }

fn desk(name) = {
    handle Registration {
        stop reason => reason
    }
    strict(name)
}

print("${desk("")}\n${desk("Ada")}")
```

```text
Missing name
Hello, Ada!
```

Think of `perform Registration.stop(...)` as a throw and `handle Registration` as the matching catch. The handler covers the rest of its block. When the name is empty, the handler’s answer becomes the value of that block.

The compiler checks the effect named by `!Registration`. A caller can handle it here or pass the requirement up to its own caller. An unhandled operation cannot escape the program’s entry point.

## Supply a value and resume a continuation

For the designer’s preview, let the handler choose a replacement name. A `control` operation can request a value. Here `missing` takes no arguments and asks for a string.

```osprey
effect Badge {
    control missing: fn() -> string
}

fn greeting(input) !Badge = {
    let name = if input == "" {
        perform Badge.missing()
    } else { input }
    "Hello, ${name}!"
}

fn preview(input) = {
    handle Badge {
        missing => resume("Guest")
    }
    greeting(input)
}

print("${preview("")}\n${preview("Ada")}")
```

```text
Hello, Guest!
Hello, Ada!
```

{{ capture("/assets/images/guides/badge-continuation.png", "The path from resume on line 14 back to perform Badge.missing() on line 7.", "The handler supplies Guest at the point where the greeting asked for a name.", 1920, 1080) }}

1. With an empty input, `perform Badge.missing()` pauses the greeting.
2. The handler calls `resume("Guest")`. The suspended expression now has the value `"Guest"`.
3. The function binds that value to `name` and formats the greeting. The completed greeting comes back through `resume`.

That remaining work is the **continuation**. This handler can resume it at most once. It picks up at the request, so earlier work doesn’t run twice. With `"Ada"` the function never asks for a replacement.

**Change `"Guest"` to `"Visitor"` in the handler.** Only the first line changes. Use this pattern when different callers need different recovery rules. For one fixed default, prefer `?:`.

See [effects and handlers](/docs/effects/) and [resumptions](/docs/resumptions/) for more examples. Run the resuming example natively. WebAssembly and mobile C ABI builds don’t support this continuation.

## Flat pipelines with `use` and `?:`

A checkout needs both a customer and enough credit. `use x <- andThen(...)` passes the rest of the block to the next step and stops on the first failure. When a default value is all you need, `?:` handles the failure inline.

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

The first call succeeds. The second reaches the credit check and fails. The last one fails in `findCustomer`, skips the credit check and uses the fallback.

## Safe math with `try`

In Osprey, `try` handles arithmetic faults. It evaluates an expression and returns `Result<T, ArithFault>`. Evaluation stops at the first arithmetic fault.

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

## Video transcript

{% videoTranscript video %}
