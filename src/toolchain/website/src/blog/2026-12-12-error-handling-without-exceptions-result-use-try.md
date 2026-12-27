---
layout: page.njk
title: "Result, use, and try: Error Handling Without Exceptions"
excerpt: "Errors as values beat hidden exceptions, until boilerplate and checked-math wrappers get in the way. Here is how Osprey's new error handling keeps Result, Option, flat use pipelines, and try/finally ergonomic—with no exceptions, null, or unwrap panics."
description: "How Osprey's error handling combines typed Result values, Option, flat use pipelines, and try/finally for checked arithmetic—no exceptions, null, or panics."
date: 2026-12-12
tags: ["blog", "error-handling", "result-type", "checked-arithmetic", "try-finally", "language-design"]
author: "Christian Findlay"
readingTime: 6
image: /assets/images/blog/error-handling-result-use-try.png
imageWebp: /assets/images/blog/error-handling-result-use-try.webp
imageAlt: "A glowing glass marble rests where a single track splits into two paths, one bright cyan and the other ice blue."
---

> **Correction, 27 December 2026.** An earlier version of this post said that Osprey's proof kernel checks every rule of this design. It doesn't. Those theorems were about small models written by hand, not about the compiler, and they are deleted. The rules are tested, not proven. See [where Osprey stands today](/docs/proofs/formal-verification/#where-osprey-stands-today).

Every developer who tries **error handling without exceptions** hits the same trade-off. Exceptions hide exit paths until production breaks; returning **errors as values** fixes that visibility, until repetitive `if err != nil` checks or `.checked_add()` wrappers clutter ordinary code.

[Osprey](/) is safe, elegant and fast—and its redesigned error handling closes that ergonomics gap. You get typed `Result<T, E>` and `Option<T>` values, flat `use` pipelines instead of nested callbacks, one `try` around an entire math expression instead of per-operator wrappers, and `finally` for guaranteed cleanup. No `throw`, no `null`, and no `.unwrap()` panics.

```mermaid
flowchart LR
  Input["Input"] --> Pipe["use x &lt;- andThen(...)<br/>Flat pipeline steps"]
  Pipe --> Math["try { formula }<br/>Checked math once"]
  Math --> Cleanup["finally { release() }<br/>Runs once on every exit"]
  Cleanup --> Match["match Result"]
  Match --> Ok["Success { value }"]
  Match --> Err["Error { message }"]
```

## Result type vs exceptions: why both sides complain

The [Go team popularized "errors are values"](https://go.dev/blog/errors-are-values) so failures stay visible in ordinary control flow, and [Rust's `Result<T, E>`](https://doc.rust-lang.org/book/ch09-02-recoverable-errors-with-result.html) showed that compilers can enforce exhaustive error handling at build time. Yet two real-world pain points keep coming up:

- **Escape hatches reintroduce crashes.** In a [2024 IEEE Transactions on Software Engineering study of 110 unexpected Rust panic issues](https://doi.org/10.1109/TSE.2024.3380393), **39** came from calling `.unwrap()` or `.expect()` on a `Result` or `Option` instead of handling the failure.
- **Integer overflow is either noisy or inconsistent.** In [Rust (RFC 0560)](https://github.com/rust-lang/rfcs/blob/master/text/0560-integer-overflow.md), `+` panics in debug builds and silently wraps in release builds unless you rewrite every operator as `checked_add`, `checked_mul`, or `saturating_sub`. Go wraps silently; Java requires `Math.addExact` exceptions.

| Concern | Exceptions (Java, Python, C#) | Go (`if err != nil`) | Rust (`Result` + `checked_*`) | Osprey (new model) |
| --- | --- | --- | --- | --- |
| Error visibility | Hidden `throw` paths | Explicit return value | Explicit `Result<T, E>` | Explicit `Result<T, E>` |
| Boilerplate on chains | Low, at the cost of hidden exits | Repetitive `if err != nil` | Compact `?` operator | Flat `use` pipelines + `?:` |
| `.unwrap()` / panics | Uncaught exceptions crash | `panic` crashes | `.unwrap()` panics | No `unwrap()`, no panics |
| `null` crashes | Common (`NullPointerException`) | Nil-pointer dereference | `Option<T>` | `Option<T>`, no `null` |
| Integer overflow | Silent wrap or arbitrary-precision cost | Silent wrap | Debug panic / release wrap, or `checked_*` | Normal operators under one `try` |

Osprey removes the escape hatches and keeps the syntax light.

## Flat error pipelines with `use` and `?:`

Chaining fallible calls with nested callbacks turns business logic into a triangle of closing braces. Osprey's `use` statement—already shipped in `0.39.2`—flattens any callback chain without introducing a separate `async` or exception runtime.

This example uses the new `Error` constructor. It checks a customer’s credit before charging the order.

{% include "checkout-example.njk" %}

```text
charged Ada 120
declined: Bob needs 120, has 50
fallback
```

{% figure "/assets/images/blog/error-handling-checkout-playground.png", "Osprey Playground running the flat use customer checkout pipeline and printing charged Ada 120, declined Bob, and fallback", "Running the checkout pipeline in the Playground shows top-to-bottom use chaining and ?: fallback in action." %}

Three things keep this ergonomic:

1. **Top-to-bottom reading.** Each `use` step binds the success value and short-circuits on the first failure. The parser rewrites it to ordinary calls, so runtime output is byte-identical.
2. **One-line fallbacks with `?:`.** When a default makes sense (`charge(3, 120) ?: "fallback"`), you skip writing a full `match`.
3. **Zero-argument scopes with `use <-`.** Writing `use <- withLock(lock)` wraps setup and teardown around the rest of a block without extra indentation—so we dropped a proposed duplicate `with` keyword in favor of the shipped `use <-` syntax ([block expressions](/spec/0008-blockexpressions/#flat-binding-with-use-block-use)).

## Checked arithmetic without wrapper noise: one `try`

Checked math usually forces a miserable choice: live with silent integer overflow, or turn readable formulas into chains of `checkedAdd(checkedMul(a, b), c)`.

In Osprey's new error model, you write ordinary arithmetic (`+`, `-`, `*`, `intDiv`, `%`) and wrap the boundary in **one `try`**. Any overflow, divide-by-zero, or remainder-by-zero inside that expression—or inside helpers it calls—stops immediately and returns a `Result<T, ArithFault>`:

```osprey
// One-line fallback when a default is enough:
fn evenlyDivisible(total, parts) = try total % parts == 0 ?: false
fn price(a, b, c, d) = try a * b + intDiv(c, d) ?: 0

// Inspect the exact fault across a multi-step calculation:
fn settleLedger(entries: List<int>, feeBps: int) = {
    let gross = foldList(entries, 0, fn(acc, x) => acc + x)
    let fee   = intDiv(gross * feeBps, 10000)
    gross - fee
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
```

{% figure "/assets/images/blog/error-handling-settle-ledger-try-playground.png", "Osprey Playground running settleLedger under one try boundary, settling valid entries and catching ledger overflow as a typed ArithKind Error", "One try boundary around settleLedger keeps ordinary arithmetic clean and catches overflow as a typed Error." %}

When a block also owns a resource, `try { ... } finally { ... }` guarantees cleanup runs once whether the body succeeds or faults:

```osprey
let summary = try { work(conn) } finally { close(conn) }
```

{% figure "/assets/images/blog/error-handling-try-finally-flow.png", "Osprey try/finally control flow showing guaranteed single cleanup whether the protected block succeeds or faults", "try { ... } finally { ... } runs cleanup exactly once on both normal return and arithmetic fault." %}

This works consistently across Osprey's syntax flavors: Default and ML use `try`, while Python, TypeScript, and Dart flavors spell it `attempt(lambda: ...)` / `attempt(() => ...)`. For hashing or DSP where wraparound or clamping is intentional, `wrapAdd` and `satAdd` need no `try` at all. Even GPU kernels follow the same rule, returning `Result<GpuBuffer<T>, ArithFault>` at the kernel boundary instead of aborting the process.

## Typed failures, `Option`, and compiler guardrails

Shipped `0.39.2` spells errors `Error { message }` with a `string` payload. The new error model upgrades every part of that contract:

- **Typed `Error { message }` payloads.** `E` in `Result<T, E>` can be any union, record, or primitive—never forced into a string. If you inspect cases of a failure union in a `match` and later add a new failure case, the compiler rejects every incomplete `match`.
- **No forgotten results.** The new `unused-result` lint catches discarded `Result` values in both the CLI and the editor, and there is no `.unwrap()` escape hatch anywhere in the prelude.
- **`Option<T>` for absence, not failure.** Missing values (`input()`, `discardError`) use `Option<T>` (`Some { value }` | `None`), keeping normal absence distinct from errors—with zero `null` references.
- **Typed deadlines on background work.** `spawn(deadline: 2000)` bounds a worker in milliseconds and turns expiry into `Error { message: DeadlineExceeded }` instead of a hung task.
- **Simpler, predictable control flow.** We also cut multi-shot branching (`control many` / `replayable`) across every flavor so control flow stays single-shot and predictable, while planned early-exit `control abort` runs cleanly on native, WebAssembly, and mobile targets.

{% figure "/assets/images/blog/error-handling-missing-arith-arm-error.png", "Osprey Playground compile error rejecting an incomplete match on ArithKind that omits DivideByZero and RemainderByZero", "Omitting any case from a closed Error union stops compilation and lists every missing arm." %}

## What runs today vs what is landing next

We keep docs honest about what is in your installed binary versus what is actively landing on the compiler branch:

| Capability | Shipped (`0.39.2`) | Next release (in progress) |
| --- | --- | --- |
| `Result`, `?:`, exhaustive `match`, no `unwrap()` | Yes (`Error { message }`) | Upgraded to typed `Error { message }` |
| Flat pipelines (`use x <-`, `use <-`) | Yes | Yes |
| `Option<T>`, `orDefault`, `discardError`, `mapError`, `unused-result` lint | — | Landed on development branch |
| `try`, `try … finally`, `ArithFault`, `attempt(...)` | Per-region overflow rules | Arithmetic faults caught by `try` on host and GPU |
| `spawn(deadline: ms)` & `DeadlineExceeded` | — | Planned in the error-model rollout |
| Multi-shot `control many` / `replayable` | Deferred | Rejected across all flavors (landed on dev branch) |

Read the concise [Error handling guide](/docs/error-handling/) for examples in Default and ML, check [Feature status](/status/) for target support, or track each checkbox in [the error-model plan](https://github.com/Nimblesite/osprey/blob/main/docs/plans/safety/error-model.md).

Osprey is actively evolving. Try it on your own projects and see how it fits your work.
