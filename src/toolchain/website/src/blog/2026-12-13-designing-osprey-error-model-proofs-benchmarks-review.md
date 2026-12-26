---
layout: page.njk
title: "Designing Osprey's Error Model: Proofs, Benchmarks, and Review"
excerpt: "Osprey's error model was not chosen by intuition. Every rule survived thirteen canvassed designs, C benchmarks, live compiler probes, 526 kernel-checked proofs about models of the design, and seven drafts of adversarial review before three reviewers signed off unanimously."
description: "How Osprey's error model was engineered through thirteen canvassed designs, C microbenchmarks, workshopped compiler probes, Lean proofs about models of the design, and adversarial review."
date: 2026-12-13
tags: ["blog", "error-handling", "language-design", "formal-verification", "benchmarking", "checked-arithmetic"]
author: "Christian Findlay"
readingTime: 9
image: /assets/images/blog/three-agents-error-model.png
imageWebp: /assets/images/blog/three-agents-error-model.webp
imageAlt: "Three drafting pens meet at a single point inside a luminous triangle on a midnight-blue blueprint."
---

> **Correction, 25 December 2026.** An earlier version of this post let the Lean proofs sound like proofs about the compiler. They are not. They are about small models of the design rules, written by hand in Lean, and nothing connects those models to the shipped code. We broke two of the compiler's checks on purpose, and every theorem still passed. Tests of the real compiler did fail. With the check on endless recursion broken, a compiler probe caught it: a worker no longer stopped at its deadline. With the check on self-referencing types broken, a compiler unit test caught it. The wording below now says what each check covers.

The [previous post](/blog/2026-12-12-error-handling-without-exceptions-result-use-try/) showed what Osprey's error handling looks like in practice: `Result`, `use`, `?:`, `try`, `finally`, and fiber deadlines. This post is about the engineering gauntlet that produced those rules.

Language design often settles on taste or analogy. Here, every rule had to earn its place through a repeatable process: **canvassing competing designs**, **benchmarking real implementations in C and on the compiler**, **workshopping concrete code examples and hostile probes**, **checking models of the rules in Lean and Osprey's own proof kernel**, and putting every draft through **adversarial review**. Three reviewing agents had to sign the exact same specification text unanimously before a single rule was accepted — the unanimous sign-off was the gate, not the story; the evidence that survived the gate was.

## The flaw that triggered the overhaul

Osprey's integer arithmetic was already checked: an overflow or a zero divisor raised the `Arith` effect. Any user handler could answer it, though, and a handler could also resume the arithmetic with an invented value. One small probe exposed the flaw in three lines of output: `evenly=0`, `by_zero=0`, `same=true`. A division by zero and an exact division produced the same answer, and nothing in the program warned the caller.

That was not a theoretical corner case. An audit of the repository's own Osprey code found 70 `Arith` handler arms returning a literal `0` or one of the operands. A language built to keep failure visible was letting checked arithmetic fail silently.

{% figure "/assets/images/blog/error-model-probe-fakes-value.png", "Osprey Playground running probe_handler_fakes_value.osp, showing evenly=Success(0), by_zero=Error({ kind: RemainderByZero }), and same=false.", "Live run of probe_handler_fakes_value.osp under the new sealed Arith model: a valid zero remainder and a zero divisor can no longer collapse to the same value." %}

## Canvassing thirteen designs and benchmarking every candidate

Rather than patching the first syntax idea that came to mind, the review canvassed **thirteen distinct approaches** to checked arithmetic and error propagation. Every candidate was tested against C microbenchmarks, live probes on the compiler, or formal Lean counterexamples. Twelve were eliminated on measured evidence:

- **Jumping directly to the handler** (`setjmp`/`longjmp`) cost **4.71×** on a recursive benchmark under ARC because every frame has to register its owned values for unwinding, and **1.16×** even on a flat 12-operator expression. It also relies on C11 unwinding semantics that cannot run on WebAssembly.
- **Returning a tagged struct with every scalar value** cost **1.26×** on scalar code and **2.32×** once the tag pushed a 16-byte struct out of registers. Chaining per-operator `Result` combinators across un-inlined call boundaries ran **5.94×** slower (`31.16 ns/call`) than a fused `try` exit (`5.25 ns/call`).
- **Unbounded integers** with a defined `x / 0` ran **5.56×** slower than wrapping arithmetic and could not execute inside a GPU kernel.
- **Resumable arms, restarts, and effect tunnelling** all brought back the original corruption: a handler several modules up the call stack could still invent a substitute number inside code never written to expect one.

The sole survivor was the simplest design: **seal `Arith`**. User code cannot install an `Arith` handler. The only entry point is `try`, which captures faults across the entire expression to its right as a `Result<T, ArithFault>`. Aborts lower to an explicit context passed to each function and checked on return — costing **1.04×** on the recursive benchmark across every memory mode and WebAssembly, **5.25 ns/call (1.00×)** on the 12-operator C prototype, and **1.270 ns/iter (1.00×)** for Rule 12 loop deadline polling.

{% figure "/assets/images/blog/error-model-c-benchmarks.png", "Terminal output of bench_elegance_perf.c compiled with clang -O2 on Apple M4 Max comparing Rule 2 fused try exit (5.25 ns/call, 1.00x) against un-inlined Result chains (31.16 ns/call, 5.94x), _setjmp (6.07 ns/call, 1.16x), and Rule 12 loop poll cost (1.270 ns/iter, 1.00x).", "Live ARM64 C11 microbenchmark (bench_elegance_perf.c) comparing a fused try abort exit against per-operator Result chaining, _setjmp, and loop-deadline polling." %}

```osprey
fn average(total: int, count: int) = try total / count ?: 0
```

The fallback is now explicit at the call site where a reader can audit it, never smuggled in by a distant handler.

### Refuting a syntactic "lossy" marker with Lean

One appealing candidate was a compiler marker flagging functions that silently discard errors. Workshopping real examples broke it from both sides: Lean counterexamples in `LossyCounterProofs.lean` proved that any eliminator `R T E -> T` whose success arm acts as the identity collapses failures onto valid outputs — and even a non-identity arm (`v + 1` vs `0`) still collapses `Error` onto `Success(-1)` while slipping past an identity-shape check. Meanwhile, honest HTTP status mappers got flagged falsely. Deciding whether arbitrary code semantically loses an error reduces to a non-trivial semantic property, so Rice's theorem rules out a sound and complete syntactic checker.

{% figure "/assets/images/blog/error-model-lossy-counterexample.png", "Lean 4 source of LossyCounterProofs.lean proving guarded_collapses, identity_eliminator_always_collapses, and nonidentity_eliminator_still_collapses, checked by Osprey's kernel.", "Formal counterexamples in LossyCounterProofs.lean that ruled out a syntactic lossy-error marker and established constructor-distinct separation instead." %}

## Workshopping probes, seven drafts, and adversarial review

Every candidate rule was workshopped through concrete Osprey programs across Default, ML, Python, and TypeScript syntax flavors before a line of specification text was frozen. The working standard that emerged was **evidence over authority**: a published paper weighs less than a machine-checked proof or a reproduced compiler run. Thirty primary sources were fetched as original PDFs and quoted verbatim from extracted text; one source that could not be obtained was withdrawn so nothing rests on memory. Because no paper evaluates all twelve rules together, the combined design had to be verified end to end.

The specification went through **seven full drafts**. Adversarial review was deliberately hostile: Draft 6 was signed by two reviewers and then rejected by the third when a counterexample broke one of its clauses, forcing the signatures to be withdrawn. Process failures — including claims stated before the supporting benchmark ran, and an unreviewed rule rename — stayed in the public draft history rather than being scrubbed. A rule reached the specification only when every counterexample was answered, every probe passed (`144 checks, 0 failed`), and all three reviewers signed the exact same text.

{% figure "/assets/images/blog/error-model-rule-coverage.png", "Terminal output of rule_coverage.sh mapping every one of the twelve signed error-model rules to its named kernel-checked Lean theorems.", "rule_coverage.sh checks that a theorem is named for each of the 12 signed rules. The theorems are about models of the rules, not the compiler." %}

## Closing six specification gaps

Even after Draft 7 passed unanimous review, adversarial auditing of concrete code examples uncovered **six places** where the signed prose left implementation details underspecified:

1. **Foreign totality.** The spec allowed an `extern` function to be declared total but gave no syntax. Resolution: `extern fn f(...) -> T ![]` with an empty effect row (spelled `@requires()` in the Python flavor); omitting the row adds `div`.
2. **The deadline operand.** `spawn(deadline: 50ms)` used a duration literal Osprey does not have. Resolution: `d: int` is a millisecond budget evaluated once and stored as `satAdd(now, d)` against a monotonic clock.
3. **The daemon token.** `spawnDaemon(token)` lacked a concrete type. Resolution: an opaque `DaemonToken` passed only to `main`, forwardable but unforgeable.
4. **`try { } finally { }`.** A signed code example used this form before any grammar rule defined it. Resolution: explicit parser support desugaring directly to the sealed `Arith` handler's `finally` clause, with Default and ML producing the same tree.
5. **Wildcards inside `Error`.** Once a `match` inspects one case of a failure union, every reachable failure case must be named explicitly; discarding the whole `Error` payload remains allowed.
6. **GPU kernel faults.** An unreviewed patch had added a separate `GpuKernelError` type. The review reverted it even though it compiled cleanly: a device arithmetic fault returns `Error` carrying `ArithFault` with the exact same lowest-index fault as host execution, while driver/OOM failures stay a separate `GpuBackend` abort.

The Lean models helped find these gaps. Each model also has **deliberately broken variants** — such as letting `try` swallow `DeadlineExceeded`, allowing a wildcard beside a named `Error` case, or running `finally` twice — and the proofs must fail for every one. When this post was written, that was **526 theorems** and **78 broken variants**, replayed in Osprey's own proof kernel under tracing GC, Perceus ARC, and WebAssembly.

A proof that still passes when the implementation breaks proves nothing about the implementation, and that is the limit here: the broken variants change the model, not the compiler. The compiler's behaviour is covered by the probes, which run real programs through it.

{% figure "/assets/images/blog/error-model-kernel-replay-mutants.png", "Terminal output of verify_osprey_kernel.sh passing 526 theorems across 1,578 GC, ARC, and WebAssembly kernel replays and rejecting 78 deliberate broken mutants in 53.8 seconds.", "verify_osprey_kernel.sh replaying the Lean models in Osprey's GC, ARC, and WebAssembly kernels and rejecting 78 broken variants of the models." %}

## Recursion termination: the counterexample that changed the rule

Because divergent code carries the `div` effect — and a `div` fiber requires an explicit deadline — the compiler needs a sound rule for which recursive functions are guaranteed to terminate. The first workshopped proposal accepted any recursive function where each self-call shrank *some* parameter.

Adversarial testing broke that rule with one two-line example: `ping(true, [1], [])` calls `ping(false, [], [1])` by shrinking its first list, and the false branch calls `ping(true, [1], [])` by shrinking its second list. Each individual call shrinks a parameter, yet the pair loops forever. `RecursionDescentProofs.lean` states both in a model: the failure (`per_call_parameter_choice_loops`) and the fix (`fixed_parameter_descent_terminates`): a single fixed parameter must shrink structurally on every self-call, such as `rest` in `[_, ...rest]`. Everything else carries `div`, including `countdown(n - 1)`. A follow-up proposal for bounded integer steps (`c + 1` under `c < cols`) has passing Lean proofs about the model, but has not yet earned unanimous sign-off from all three reviewers — so it stays out of the specification.

{% figure "/assets/images/blog/error-model-recursion-descent-proof.png", "Lean 4 source of RecursionDescentProofs.lean proving fixed_parameter_descent_terminates and the ping counterexample per_call_parameter_choice_loops, plus kernel mutant rejection output.", "RecursionDescentProofs.lean: the ping counterexample that replaced per-call parameter shrinking with fixed-parameter structural descent." %}

## Where the rules live now

The signed rules are now part of Osprey's specifications: [`Result`](/spec/0004-typesystem/), [pattern matching](/spec/0007-patternmatching/), [arithmetic effects](/spec/0037-arithmeticeffects/), and [fiber deadlines](/spec/0011-lightweightfibersandconcurrency/). The compiler probes live in `src/toolchain/benchmarks/proof/error-model/`. They run real Osprey programs through the compiler in CI and are the check on what ships. After the correction above, the Lean models were deleted together with the C prototypes and microbenchmarks beside them. The git history keeps all of them.

Proving the shipped checks themselves, rather than a model of them, is still open work.
