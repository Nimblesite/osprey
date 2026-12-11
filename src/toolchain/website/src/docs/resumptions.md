---
mlTwins: manual
layout: page
title: "Resumptions and the control keyword"
description: "How resumptions pause, wrap, or stop code mid-flight in Osprey: a plain-English guide, real-world scenarios, the control keyword, and multi-shot many handlers."
permalink: /docs/resumptions/
tags: [algebraic-effects, resumptions, control, handlers]
---

**A resumption is a bookmark inside a running function.** With an ordinary [algebraic effect](/docs/effects/) (a **value operation**), your function makes a request, the handler returns an answer, and execution continues like a regular call. With a resumption, the handler receives that bookmark as `resume` and decides what happens next:

- **Call `resume(value)`** to jump back to the bookmark, pass `value` in, and regain control after the function finishes.
- **Skip `resume`** to stop the function immediately and return a result directly, with no exception to catch.

```mermaid
sequenceDiagram
    participant F as Function
    participant H as Handler
    F->>H: perform Tx.begin("ord-7") — pauses here
    Note over H: Setup (open transaction)
    H->>F: resume() — jumps back to bookmark
    Note over F: Runs remaining statements
    F-->>H: returns "charged ord-7"
    Note over H: Cleanup (commit transaction)
    H-->>F: final result returned to caller
```

## Real-world scenarios

Value operations always return immediately and never hear when the caller ends. Resumptions are needed whenever a handler must **wrap** or **halt** the remaining work:

- **Transactions, locks, and tracing spans:** Open a resource, call `resume()` to run the business logic, and always commit or release when `resume()` returns.
- **Authorization and early stop:** Check a role or quota deep in a call stack; if denied, skip `resume` to halt cleanly without threading `if` checks or exceptions through every caller.
- **Cooperative pausing:** Pause a task waiting on I/O, a timer, or a stream, let a scheduler run other work, and call `resume(data)` once the value arrives — straight-line code with no callbacks or `async`/`await`.

### Wrapping work in a transaction

`chargeOrder` opens a transaction and never commits it. `commit` resumes the order and commits afterward; `readOnly` skips `resume`, so the debit never runs.

```osprey
effect Tx { control begin: fn(string) -> Unit }
effect Log { write: fn(string) -> Unit }

fn chargeOrder(orderId) = {
    perform Tx.begin(orderId)
    perform Log.write("debited ${orderId}")
    "charged ${orderId}"
}

let commit = handler Tx {
    begin id => {
        perform Log.write("open ${id}")
        let result = resume()
        perform Log.write("commit ${id}")
        result
    }
}

let readOnly = handler Tx {
    begin id => "blocked ${id}: maintenance mode"
}

let console = handler Log { write msg => print(msg) }
let live = console(fn() => commit(fn() => chargeOrder("ord-7")))
let blocked = console(fn() => readOnly(fn() => chargeOrder("ord-8")))
print("${live} | ${blocked}")
```

```osprey-ml
effect Tx
    control begin : string => Unit

effect Log
    write : string => Unit

chargeOrder orderId =
    perform Tx.begin orderId
    perform Log.write "debited ${orderId}"
    "charged ${orderId}"

commit = handler Tx
    begin id =>
        perform Log.write "open ${id}"
        result = resume ()
        perform Log.write "commit ${id}"
        result

readOnly = handler Tx
    begin id => "blocked ${id}: maintenance mode"

console = handler Log
    write msg => print msg

live = console (\() => commit (\() => chargeOrder "ord-7"))
blocked = console (\() => readOnly (\() => chargeOrder "ord-8"))
print "${live} | ${blocked}"
```

```text
open ord-7
debited ord-7
commit ord-7
charged ord-7 | blocked ord-8: maintenance mode
```

### Stopping early on authorization

`deleteAccount` asks `Auth.requireRole("admin")` for the actor. `asAdmin` resumes with `"ada"`; `asGuest` stops immediately without calling `resume`.

```osprey
effect Auth { control requireRole: fn(string) -> string }

fn deleteAccount(target) = {
    let actor = perform Auth.requireRole("admin")
    "deleted ${target} by ${actor}"
}

let asAdmin = handler Auth { requireRole _ => resume("ada") }
let asGuest = handler Auth { requireRole role => "denied: requires ${role}" }

let ok = asAdmin(fn() => deleteAccount("acct-42"))
let no = asGuest(fn() => deleteAccount("acct-42"))
print("${ok} | ${no}")
```

```osprey-ml
effect Auth
    control requireRole : string => string

deleteAccount target =
    actor = perform Auth.requireRole "admin"
    "deleted ${target} by ${actor}"

asAdmin = handler Auth
    requireRole _ => resume "ada"

asGuest = handler Auth
    requireRole role => "denied: requires ${role}"

ok = asAdmin (\() => deleteAccount "acct-42")
no = asGuest (\() => deleteAccount "acct-42")
print "${ok} | ${no}"
```

```text
deleted acct-42 by ada | denied: requires admin
```

## The `control` keyword

Without `control`, an operation is a **value operation**: the caller always continues and `resume` is not in scope. Adding `control` exposes `resume` and declares how many times a handler may call it, so swapping handlers cannot silently change control flow.

| Declaration | Calls to `resume` | Support |
| --- | --- | --- |
| `control op` (or `control once op`) | At most once (`0` or `1`) | Native targets |
| `control abort op` | Never (`0`) | Planned in the [target error model](/spec/0037-arithmeticeffects/) ([status](/status/#algebraic-effects)) |
| `control many op` | Any number of times | Native targets and WebAssembly |

`resume` is scoped to its handler arm (never stored or captured in a closure). Python flavor marks control operations with `@control` alongside `@once` or `@many`.

## Multi-shot resumptions: `many`

Declaring `control many` lets a handler call `resume` multiple times on the same bookmark, replaying everything after the `perform` with different answers while skipping everything before it. That fits specialized search and exploration tasks where ordinary code would otherwise track branching state by hand: backtracking dependency or constraint solvers (trying a candidate version, schedule slot, or puzzle value and rewinding on conflict), probabilistic inference (scoring weighted branches), and what-if evaluation (running one business rule against several candidate policies to collect every outcome). Because code after the request runs repeatedly, the compiler rejects mutable state and non-replayable side effects inside a `many` region unless marked `replayable`, and compiles `many` to plain closures so native targets and WebAssembly produce identical output.

## See also

[Algebraic effects](/docs/effects/) · [Feature status](/status/#algebraic-effects) · [Effects specification](/spec/0017-algebraiceffects/)
