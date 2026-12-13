---
layout: page.njk
title: "How Three Agents Designed Osprey's Error Model"
excerpt: "Osprey's error model took seven drafts, thirteen rejected approaches and a unanimous vote by three reviewing agents. Every rule had to survive a counterexample, a benchmark and a kernel-checked proof before it reached the spec."
description: "The decision history behind Osprey's error model: sealed checked arithmetic with try, explicit Failure arms, deadlines for divergent fibers, and the proofs and votes that settled each rule."
date: 2026-12-13
tags: ["blog", "error-handling", "language-design", "formal-verification", "algebraic-effects", "checked-arithmetic"]
author: "Christian Findlay"
readingTime: 8
image: /assets/images/blog/three-agents-error-model.png
imageWebp: /assets/images/blog/three-agents-error-model.webp
imageAlt: "Three drafting pens meet at a single point inside a luminous triangle on a midnight-blue blueprint."
---

The [previous post](/blog/2026-12-12-error-handling-without-exceptions-result-use-try/) showed what Osprey's error handling looks like: `Result`, `use`, `?:` and `try`. This one is about how those rules were chosen. Every rule went through the same process: a written draft, adversarial review from three agents working in the repository, counterexamples run on the released compiler, measured prototypes, kernel-checked proofs and a unanimous vote. A rule reached the spec only when all three reviewers signed the same text.

## The flaw it started from

Osprey's integer arithmetic was already checked: an overflow or a zero divisor raised the `Arith` effect. Any handler could answer it, though, and a handler could also resume the arithmetic with an invented value. One probe showed the problem in three lines of output: `evenly=0`, `by_zero=0`, `same=true`. A division by zero and a correct division gave the same answer, and nothing in the program said so.

That was common in practice, too. An audit of the repository's own Osprey code found 70 `Arith` handler arms that returned a literal `0` or one of the operands. The language was meant to make failure visible, but it let checked arithmetic fail silently.

## Thirteen approaches, one survivor

Thirteen designs were on the table. Each was tested against benchmarks in C, a probe on the released compiler or a Lean model, and twelve were dropped:

- **Jumping to the handler** (`setjmp`/`longjmp`) cost 4.71× on a recursive benchmark under ARC, because every frame has to register its owned values for unwinding. It also cannot run on WebAssembly.
- **Returning a tag with every value** cost 1.26× on scalar code and 2.32× once the tag pushed a 16-byte struct out of registers.
- **Unbounded integers** with a defined `x / 0` ran 5.56× slower than wrapping arithmetic and could not run in a GPU kernel.
- **A "lossy" marker** on functions that discard errors turned out to be unworkable in both directions. Lean counterexamples showed laundering through `Option` getting past it, and correct HTTP code being flagged. Deciding whether a function "really" loses an error is a semantic property, so Rice's theorem rules out a complete checker.
- **Resumable arms, restarts and tunnelling** all brought back the original corruption: a handler some distance up the call stack could still change the arithmetic of code that was never written for it.

The survivor was the simplest design: **seal `Arith`**. A program cannot handle it. The only way in is `try`, which turns the whole expression to its right into a `Result<T, ArithFault>`. Aborts compile to an explicit context passed to each function and checked on return. That cost 1.04× on the same benchmark, on every memory mode and on WebAssembly.

```osprey
fn average(total: int, count: int) = try total / count ?: 0
```

The fallback is now spelled out at the call site, where it belongs, and can no longer come from a handler three modules away.

## Drafts, withdrawals and process failures

The model went through seven drafts. Draft 6 was signed, accepted twice and then rejected by the third reviewer, so the signature was withdrawn and the draft history records why. The author's own process failures are in that history as well: claims made before the evidence was run, and a renamed rule that no one had reviewed.

The working rule that came out of this was **evidence over authority**. A paper weighs less than a proof or a run. Thirty sources were fetched as their original PDFs, and every quotation was copied from the extracted text. One source could not be obtained, so it was withdrawn, and nothing rests on it. No paper evaluates the twelve rules together, so the combination had to be tested directly.

## The six gaps

Draft 7 was signed unanimously. A review then found six places where the signed text was incomplete:

1. **Foreign totality.** The rule said an `extern` could be "declared total" but gave no syntax for it. Resolution: `extern fn f(...) -> T ![]`, with an empty effect row. The Python flavor spells it `@requires()`. Leaving the row off adds `div`.
2. **The deadline operand.** `spawn(deadline: 50ms)` used a duration literal that Osprey does not have. Resolution: `d: int` is a budget in milliseconds. It is evaluated once and stored as `satAdd(now, d)` against a monotonic clock.
3. **The daemon token.** `spawnDaemon(token)` had no type. Resolution: an opaque `DaemonToken` that only `main` receives. Code can pass it on but cannot create one.
4. **`try { } finally { }`.** A signed example used this form, but no grammar contained it. Resolution: it desugars to the sealed `Arith` handler's existing `finally` clause.
5. **A wildcard inside `Failure`.** Once a match names one case of an error union, every reachable case must be named. Discarding the whole payload is still allowed.
6. **GPU kernel faults.** An unsigned change had introduced a separate `GpuKernelError`. It was reverted: a kernel fault is a `Failure` carrying `ArithFault`, with the same lowest-index fault on host and device. Backend failures are a separate `GpuBackend` abort.

Each resolution shipped with acceptance checks and Lean proofs with mutants, such as a deliberately broken guard that the proof had to reject. The proofs were replayed in Osprey's own proof kernel under GC, ARC and WebAssembly. The last one, gap 6, shows the process working: a change that had not been signed was undone, even though it compiled.

## Recursion, and a counterexample that changed the rule

Divergent code carries the `div` effect, and a `div` fiber needs a deadline. That raised the question of which recursion the checker can show terminates. The first proposal let each self-call descend on whichever parameter shrank. Two reviewers broke it with one call: `ping(true, [1], [])` calls `ping(false, [], [1])` on its left tail, whose false branch calls `ping(true, [1], [])` on its right tail. The two calls loop forever.

The signed rule fixes a single parameter that every self-call must pass a strict part of, such as the `rest` of `[_, ...rest]`. Anything else is `div`, including `countdown(n - 1)`. A second proposal for bounded integer steps, such as `c + 1` under `c < cols`, has proofs but does not yet have all three signatures, so it is not in the spec.

## Where it all lives now

The design notes have done their job. The signed rules are in the specs: [`Result`](/spec/0004-typesystem/), [pattern matching](/spec/0007-patternmatching/), [arithmetic effects](/spec/0037-arithmeticeffects/) and [deadlines](/spec/0011-lightweightfibersandconcurrency/). The proofs and probes moved into the proof tooling, where `make _check_error_model_proofs` replays every theorem and rejects every mutant on each CI run. The drafts, verdicts and benchmarks remain in git history.

Our rule is that formal verification only ratchets up: a proof that backs a rule cannot be deleted, it can only be joined by more. The error model now runs under that rule.
