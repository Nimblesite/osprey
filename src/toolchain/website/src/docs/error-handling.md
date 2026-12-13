---
mlTwins: manual
layout: page
video: error-handling
eleventyComputed:
  title: "{{ (video | video).name }}"
description: "Learn how to match a Result, chain steps with use, check arithmetic with try, run cleanup with finally, handle deadlines and resume a continuation in Osprey."
permalink: /docs/error-handling/
tags: [error-handling, result, try, use, handlers, video]
---

{% from "native-capture.njk" import capture %}

Osprey makes failure part of a function’s type. A `Result` tells you what can come back. When you `match` on it, the compiler checks that you cover both outcomes. An effect after `!` tells you which operations need a handler.

- **Return a value or an error** with `Success` and `Failure`. Inspect both with `match`, chain steps with `use` and `andThen`, or choose a default with `?:`.
- **Check arithmetic** with `try`. A fault becomes a `Failure` that identifies what went wrong. Add `finally` to run cleanup on either path.
- **Stop or resume** with a handler. A `control abort` operation stops the current computation. A `control` operation lets the handler supply a value with `resume` and run the remaining work, called the **continuation**.

{% videoPlayer video %}

## Return a Result and match both cases

Use `Result<T, E>` when the caller should decide how to recover. The first type is the value on success. The second is the error on failure.

A badge printer needs a name. Here `checkName` returns either the name or a reason it can’t print. Both are strings, so the constructor tells them apart.

Save a block as `badge.osp` and run `osprey badge.osp --run` with the native development compiler. Each example stands alone.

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

## Turn arithmetic faults into a Result with `try`

Wrap a calculation in `try` to get a `Result<T, ArithFault>`. The first arithmetic fault ends the calculation. Inspect `error.kind` for `Overflow`, `DivideByZero` or `RemainderByZero`. The `finally` block runs once on either path.

How many full sheets can we print with twelve badges? Four badges per sheet works. Zero triggers `DivideByZero`.

```osprey
fn fullSheets(size) = try {
    intDiv(12, size)
} finally {
    print("Count finished")
}

fn layout(size) = {
    use count <- andThen(fullSheets(size))
    Success { value: "${count} full sheets" }
}

fn report(size) = layout(size) ?: "Check sheet size"

fn show(size) = print(report(size))
show(4)
show(0)
```

```text
Count finished
3 full sheets
Count finished
Check sheet size
```

### Follow the value through `use`, `andThen` and `?:`

- `use count <- andThen(fullSheets(size))` passes the rest of the block to `andThen`. On success, it binds `count` to the quotient and builds the message.
- On failure, `andThen` forwards the original error and skips the message. Only `report` replaces it, using `?:` to choose the fallback.

For a single checked addition, subtraction or multiplication, `checkedAdd`, `checkedSub` and `checkedMul` return a `Result` directly.

## Stop at a handler with `control abort`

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

`handle Registration` covers the rest of its block. When `strict` performs `Registration.stop`, the handler’s answer becomes the value of the whole block. This is the closest parallel to catching an exception.

The compiler checks the effect named by `!Registration`. A caller can handle it here or pass the requirement up to its caller. If nothing handles `Registration.stop` at program entry, compilation fails.

## Supply a value and resume a continuation

For a badge preview, let the handler choose a replacement name. A `control` operation can request a value. Here `missing` takes no arguments and asks for a string.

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

## Handle a worker deadline with `await`

Give `spawn` a budget in milliseconds. Awaiting that worker returns a `Result<T, DeadlineExceeded>`. Even a worker that returns a plain string has a typed failure path.

```osprey
fn prepare(ms) = {
    let job = spawn(deadline: ms) { "Ready" }
    match await(job) {
        Success { value } => value
        Failure { error: DeadlineExceeded } => "Timed out"
    }
}

print("${prepare(60000)}\n${prepare(0)}")
```

```text
Ready
Timed out
```

The first worker has a minute to return its value. A zero budget expires immediately. Matching `DeadlineExceeded` lets the caller decide whether to retry, show a message or pass the failure on.

## See also

[Effects and handlers](/docs/effects/) · [Testing](/docs/testing/) · [Feature status](/status/) · [Type system spec](/spec/0004-typesystem/#resultt-e--err-result) · [Arithmetic spec](/spec/0037-arithmeticeffects/)

## Video transcript

{% videoTranscript video %}
