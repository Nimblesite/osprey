---
layout: page.njk
title: "Designing Osprey's Error Model: Proofs, Benchmarks, and Review"
excerpt: "Osprey's error model was not chosen by intuition. Every rule survived thirteen canvassed designs, C benchmarks, live compiler probes, 526 kernel-checked proofs with 78 broken mutants, and seven drafts of adversarial review before three reviewers signed off unanimously."
description: "How Osprey's error model was engineered through thirteen canvassed designs, C microbenchmarks, workshopped compiler probes, kernel-checked Lean proofs with mutants, and adversarial review."
date: 2026-12-13
tags: ["blog", "error-handling", "language-design", "formal-verification", "benchmarking", "checked-arithmetic"]
author: "Christian Findlay"
readingTime: 9
image: /assets/images/blog/error-model-verification-hero.png
imageWebp: /assets/images/blog/error-model-verification-hero.webp
imageAlt: "Live verification output from bench_elegance_perf.c and verify_osprey_kernel.sh showing Rule 2 try at 2.33 ns per call, 144 passing probes, 526 theorems across 1,578 Osprey kernel replays, and 78 rejected mutants."
---

The [previous post](/blog/2026-12-12-error-handling-without-exceptions-result-use-try/) showed what Osprey's error handling looks like in practice: `Result`, `use`, `?:`, `try`, `finally`, and fiber deadlines. This post is about the engineering gauntlet that produced those rules.

Language design often settles on taste or analogy. Here, every rule had to earn its place through a repeatable process: **canvassing competing designs**, **benchmarking real implementations in C and on the compiler**, **workshopping concrete code examples and hostile probes**, **proving each invariant in Lean and Osprey's own proof kernel (with deliberately broken mutants)**, and putting every draft through **adversarial review**. Three reviewing agents had to sign the exact same specification text unanimously before a single rule was accepted — the unanimous sign-off was the gate, not the story; the evidence that survived the gate was.

## The flaw that triggered the overhaul

Osprey's integer arithmetic was already checked: an overflow or a zero divisor raised the `Arith` effect. Any user handler could answer it, though, and a handler could also resume the arithmetic with an invented value. One small probe exposed the flaw in three lines of output: `evenly=0`, `by_zero=0`, `same=true`. A division by zero and an exact division produced the same answer, and nothing in the program warned the caller.

That was not a theoretical corner case. An audit of the repository's own Osprey code found 70 `Arith` handler arms returning a literal `0` or one of the operands. A language built to keep failure visible was letting checked arithmetic fail silently.

{% figure "/assets/images/blog/error-model-probe-fakes-value.png", "Osprey Playground running probe_handler_fakes_value.osp, showing evenly=Success(0), by_zero=Failure({ kind: RemainderByZero }), and same=false.", "Live run of probe_handler_fakes_value.osp under the new sealed Arith model: a valid zero remainder and a zero divisor can no longer collapse to the same value." %}

## Canvassing thirteen designs and benchmarking every candidate

Rather than patching the first syntax idea that came to mind, the review canvassed **thirteen distinct approaches** to checked arithmetic and error propagation. Every candidate was tested against C microbenchmarks, live probes on the compiler, or formal Lean counterexamples. Twelve were eliminated on measured evidence:

- **Jumping directly to the handler** (`setjmp`/`longjmp`) cost **4.71×** on a recursive benchmark under ARC because every frame has to register its owned values for unwinding, and **2.15×** even on a flat 12-operator expression. It also relies on C11 unwinding semantics that cannot run on WebAssembly.
- **Returning a tagged struct with every scalar value** cost **1.26×** on scalar code and **2.32×** once the tag pushed a 16-byte struct out of registers. Chaining per-operator `Result` combinators across un-inlined call boundaries ran **8.31×** slower than a fused `try` exit.
- **Unbounded integers** with a defined `x / 0` ran **5.56×** slower than wrapping arithmetic and could not execute inside a GPU kernel.
- **Resumable arms, restarts, and effect tunnelling** all brought back the original corruption: a handler several modules up the call stack could still invent a substitute number inside code never written to expect one.

The sole survivor was the simplest design: **seal `Arith`**. User code cannot install an `Arith` handler. The only entry point is `try`, which captures faults across the entire expression to its right as a `Result<T, ArithFault>`. Aborts lower to an explicit context passed to each function and checked on return — costing **1.04×** on the recursive benchmark across every memory mode and WebAssembly, and **2.33 ns/call (1.00×)** on the 12-operator C prototype.

{% figure "/assets/images/blog/error-model-c-benchmarks.png", "Terminal output of bench_elegance_perf.c compiled with clang -O2 on Apple M4 Max comparing Rule 2 fused try exit (2.33 ns/call, 1.00x) against inlined Result chains (1.22x), un-inlined Result chains (8.31x), _setjmp (2.15x), and Rule 12 loop poll cost (1.01x).", "Live ARM64 C11 microbenchmark (bench_elegance_perf.c) comparing a fused try abort exit against per-operator Result chaining, _setjmp, and loop-deadline polling." %}

```osprey
fn average(total: int, count: int) = try total / count ?: 0
```

The fallback is now explicit at the call site where a reader can audit it, never smuggled in by a distant handler.

### Refuting a syntactic "lossy" marker with Lean

One appealing candidate was a compiler marker flagging functions that silently discard errors. Workshopping real examples broke it from both sides: Lean counterexamples in `LossyCounterProofs.lean` proved that any eliminator `R T E -> T` whose success arm acts as the identity collapses failures onto valid outputs — and even a non-identity arm (`v + 1` vs `0`) still collapses `Failure` onto `Success(-1)` while slipping past an identity-shape check. Meanwhile, honest HTTP status mappers got flagged falsely. Deciding whether arbitrary code semantically loses an error reduces to a non-trivial semantic property, so Rice's theorem rules out a sound and complete syntactic checker.

{% figure "/assets/images/blog/error-model-lossy-counterexample.png", "Lean 4 source of LossyCounterProofs.lean proving guarded_collapses, identity_eliminator_always_collapses, and nonidentity_eliminator_still_collapses, verified across 33 Osprey kernel replays.", "Formal counterexamples in LossyCounterProofs.lean that ruled out a syntactic lossy-error marker and established constructor-distinct separation instead." %}

## Workshopping probes, seven drafts, and adversarial review

Every candidate rule was workshopped through concrete Osprey programs across Default, ML, Python, and TypeScript syntax flavors before a line of specification text was frozen. The working standard that emerged was **evidence over authority**: a published paper weighs less than a machine-checked proof or a reproduced compiler run. Thirty primary sources were fetched as original PDFs and quoted verbatim from extracted text; one source that could not be obtained was withdrawn so nothing rests on memory. Because no paper evaluates all twelve rules together, the combined design had to be verified end to end.

The specification went through **seven full drafts**. Adversarial review was deliberately hostile: Draft 6 was signed by two reviewers and then rejected by the third when a counterexample broke one of its clauses, forcing the signatures to be withdrawn. Process failures — including claims stated before the supporting benchmark ran, and an unreviewed rule rename — stayed in the public draft history rather than being scrubbed. A rule reached the specification only when every counterexample was answered, every probe passed (`144 checks, 0 failed`), and all three reviewers signed the exact same text.

{% figure "/assets/images/blog/error-model-rule-coverage.png", "Terminal output of rule_coverage.sh mapping every one of the twelve signed error-model rules to its named kernel-checked Lean theorems.", "Automated rule_coverage.sh gate verifying that all 12 signed rules in the specification map to named, kernel-checked theorems." %}

## Closing six specification gaps with proofs and mutants

Even after Draft 7 passed unanimous review, adversarial auditing of concrete code examples uncovered **six places** where the signed prose left implementation details underspecified:

1. **Foreign totality.** The spec allowed an `extern` function to be declared total but gave no syntax. Resolution: `extern fn f(...) -> T ![]` with an empty effect row (spelled `@requires()` in the Python flavor); omitting the row adds `div`.
2. **The deadline operand.** `spawn(deadline: 50ms)` used a duration literal Osprey does not have. Resolution: `d: int` is a millisecond budget evaluated once and stored as `satAdd(now, d)` against a monotonic clock.
3. **The daemon token.** `spawnDaemon(token)` lacked a concrete type. Resolution: an opaque `DaemonToken` passed only to `main`, forwardable but unforgeable.
4. **`try { } finally { }`.** A signed code example used this form before any grammar rule defined it. Resolution: explicit parser support desugaring directly to the sealed `Arith` handler's `finally` clause, with Default/ML parity proved in Lean.
5. **Wildcards inside `Failure`.** Once a `match` inspects one case of a failure union, every reachable failure case must be named explicitly; discarding the whole `Failure` payload remains allowed.
6. **GPU kernel faults.** An unreviewed patch had added a separate `GpuKernelError` type. The review reverted it even though it compiled cleanly: a device arithmetic fault returns `Failure` carrying `ArithFault` with the exact same lowest-index fault as host execution, while driver/OOM failures stay a separate `GpuBackend` abort.

A proof that still passes when the implementation breaks proves nothing. Every rule and gap fix therefore shipped with **deliberately broken mutants** — such as letting `try` swallow `DeadlineExceeded`, allowing a wildcard beside a named `Failure` case, or running `finally` twice — that the proof kernel must reject. All **526 theorems** replay inside Osprey's own proof kernel across tracing GC, Perceus ARC, and WebAssembly (**1,578 replays**), rejecting all **78 mutants** on every CI run.

{% figure "/assets/images/blog/error-model-kernel-replay-mutants.png", "Terminal output of verify_osprey_kernel.sh passing 526 theorems across 1,578 GC, ARC, and WebAssembly kernel replays and rejecting 78 deliberate broken mutants in 53.8 seconds.", "Live verify_osprey_kernel.sh run: 20 Lean proof modules replayed across Osprey's GC, ARC, and WebAssembly kernels with 78 broken mutants rejected." %}

## Recursion termination: the counterexample that changed the rule

Because divergent code carries the `div` effect — and a `div` fiber requires an explicit deadline — the compiler needs a sound rule for which recursive functions are guaranteed to terminate. The first workshopped proposal accepted any recursive function where each self-call shrank *some* parameter.

Adversarial testing broke that rule with one two-line example: `ping(true, [1], [])` calls `ping(false, [], [1])` by shrinking its first list, and the false branch calls `ping(true, [1], [])` by shrinking its second list. Each individual call shrinks a parameter, yet the pair loops forever. `RecursionDescentProofs.lean` formalizes both the failure (`per_call_parameter_choice_loops`) and the fix (`fixed_parameter_descent_terminates`): a single fixed parameter must shrink structurally on every self-call, such as `rest` in `[_, ...rest]`. Everything else carries `div`, including `countdown(n - 1)`. A follow-up proposal for bounded integer steps (`c + 1` under `c < cols`) already has passing Lean proofs, but has not yet earned unanimous sign-off from all three reviewers — so it stays out of the specification.

{% figure "/assets/images/blog/error-model-recursion-descent-proof.png", "Lean 4 source of RecursionDescentProofs.lean proving fixed_parameter_descent_terminates and the ping counterexample per_call_parameter_choice_loops, plus kernel mutant rejection output.", "RecursionDescentProofs.lean: the ping counterexample that replaced per-call parameter shrinking with fixed-parameter structural descent." %}

## Where the verified rules live now

The signed rules are now part of Osprey's specifications: [`Result`](/spec/0004-typesystem/), [pattern matching](/spec/0007-patternmatching/), [arithmetic effects](/spec/0037-arithmeticeffects/), and [fiber deadlines](/spec/0011-lightweightfibersandconcurrency/). The C microbenchmarks, 144 compiler probes, 526 theorems, and 78 mutants live in `src/toolchain/benchmarks/proof/error-model/`, where `make _check_error_model_proofs` replays every proof and verifies every mutant rejection in CI.

Formal verification in Osprey only ratchets upward: a theorem backing a language rule cannot be weakened or deleted, only joined by more proofs as the compiler evolves. The error model now ships under that same discipline.
