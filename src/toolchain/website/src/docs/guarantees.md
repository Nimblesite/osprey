---
layout: page
title: "Guarantees: ranges the compiler checks across modules"
description: "Write a promise above a function or an effect, such as 'p is between 0 and 100', and the compiler refuses calls in any module, and handlers anywhere, that could break it. How guarantees sit between tests and formal proofs, with property tests for what they cannot cover yet."
permalink: /docs/guarantees/
tags: [testing, guarantees, property-testing, formal-verification, algebraic-effects]
---

{% from "native-capture.njk" import capture %}

**A guarantee is a promise you write above your code, and the compiler checks it before the program runs.** A [test](/docs/testing/) tries the inputs you chose. A guarantee covers every call, in this module and in every module that imports it, and stops the build at any line that could break the promise.

```osprey
// osprey: types=bounded

// @bound p in 0..100
fn half(p) = intDiv(p, 2)

fn tooBig() = half(101)   // refused: 101 is outside 0 to 100
```

```osprey-ml
// osprey: types=bounded

// @bound p in 0..100
half p = intDiv (p, 2)

tooBig = half 101   // refused: 101 is outside 0 to 100
```

> **Experimental.** Today a guarantee is an integer range (`in lo..hi`) checked by the `bounded` [type discipline](/docs/proofs/dependent-types/). General conditions (`n > 0`, `result == ...`) and `@law` equations are specified in [spec 0058](/spec/0058-contractsandverifiedcode/) and not built yet (other languages call these *contracts*).

## Why it is worth writing one

- **Closes a class of bugs.** A test checks `scale(50, 200)`; a guarantee proves no call in the module passes `150`.
- **Test doubles cannot lie.** An [effect](/docs/effects/) promise binds every handler—real bank, stub or mock—refusing any stub that breaks it.
- **Unknown is refused, never assumed.** Unbounded arguments at checked calls fail with `bounded/unknown`, and mistyped `@bound` lines error — both inside the module and across callers in other modules.
- **Documentation that cannot drift.** Promises live above the code and run on every build.
- **Zero run-time cost.** The checker erases annotations after verification, leaving the compiled code unchanged.

## Where guarantees fit: from tests to proofs

Each step below covers more inputs and asks more of the checker. Use the strongest one that reaches your code today.

| Tool | What it checks | Catches a bug | Proves there is none |
| --- | --- | --- | --- |
| [Unit tests](/docs/testing/) | the examples you wrote | for those examples | no |
| [Property tests](#property-tests-for-what-is-not-guaranteed-yet) | hundreds of generated inputs, shrunk to the smallest failure | for inputs it tries | no |
| [Hunt for bugs](/docs/hunt/) | inputs a solver derives to reach each path | for paths it reaches in its budget | no |
| **Guarantees** | every call across modules, and every handler, against the stated range | before the program runs | yes, for those calls and handlers |
| [Formal verification](/docs/proofs/formal-verification/) | a theorem, checked step by step by a proof kernel | before the program runs | yes, for the theorem |

```mermaid
flowchart LR
    T[Unit tests] -->|more inputs| P[Property tests]
    P -->|every input in range| G[Guarantees]
    G -->|any theorem| F[Formal proofs]
    F -. proves the checker .-> G
```

**Guarantees and formal verification.** A guarantee gives you formal verification without writing a proof: you state the promise, the checker proves it, and the rules of the checker's interval arithmetic are proved in [BoundedIntervals.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/BoundedIntervals.lean) ([what that covers](#what-is-proved-about-the-checker)). [Spec 0058](/spec/0058-contractsandverifiedcode/) extends guarantees to general conditions checked by the same kernel.

## Example 1: a range on a function

A module opts in with `types=bounded` in its header, then states a range above a parameter. Both ends are included, so `0..100` accepts 0 and 100:

```ospml
// osprey: types=bounded

namespace roundtrip

(** Percentages of a bounded rate: the module the `bounded` discipline checks. *)
module Percent
    (** `p` percent of `total`, for `p` between zero and one hundred. *)
    // @bound p in 0..100
    export scale (p, total) = intDiv (total * p, 100)

    (** Half of `total`, through a call the checker can bound. *)
    // @bound total in 0..100000
    export half total = scale (50, total)

    (** A quarter of `total`, from an in-range literal call. *)
    export quarter total = scale (25, total)
```

It prints `half 200 = 100` and `quarter 200 = 50`. Now change one literal, `scale (25, total)` to `scale (150, total)`:

```text
percent.ospml:16:27: bounded/out-of-range: argument `p` to `scale` is in [150, 150], outside [0, 100]
```

{{ capture("/assets/images/guides/guarantees-range-refused.png", "percent.ospml declares scale with @bound p in 0..100, then half and quarter. The terminal runs the project, which prints scale 50 200 = 100, half 200 = 100 and quarter 200 = 50, then checks a copy whose quarter calls scale (150, total): it is refused at line 16, column 27 with bounded/out-of-range, 150 outside 0 to 100.", "The example runs; one changed literal and the compiler refuses the call at its line.", 1440, 770) }}

The checker follows `+`, `-` and `*` through bounded parameters with interval arithmetic. Inside a function whose own `p` is bounded `0..50`, `scale (p + 10, total)` is in `[10, 60]` and accepted; bound that `p` `0..95` instead and the same call is refused as `[10, 105]`.

The same rules hold in every [syntax flavor](/docs/flavors/), behind that flavor's own comment marker:

```python
# osprey: flavor=python
# osprey: types=bounded
# @bound p in 0..100
def scale(p, total):
    return intDiv(total * p, 100)


def literals():
    return scale(150, 400)
```

```text
rate.py:9:11: bounded/out-of-range: argument `p` to `scale` is in [150, 150], outside [0, 100]
```

## Fixing `bounded/unknown` and what has a range

`bounded/unknown` is the diagnostic you will hit most often. The checker refuses any call whose argument has no statically tracked interval rather than assuming it is safe.

**What has a range:**
- an integer literal, including a negative literal (`0`, `100`, `-5`);
- a parameter of the enclosing function that carries its own `@bound` (or `@requires` in a handler arm);
- immutable module constants and local `let` bindings (including constants exported by imported bounded modules);
- `+`, `-`, `*`, `%` and unary `-` built from those expressions (overflowing endpoints drop to unknown);
- builtins with a known range: `min`, `max`, `satAdd`, `satSub`, `satMul`, `intDiv` (positive divisor), `bitAnd`, `shiftRight`, `length` and `listLength`;
- `if` and `match` branch narrowing (`<`, `<=`, `>`, `>=`, `==`, `!=`, `&&`, `||`, `!`, integer and `|` patterns);
- calls to functions with `@ensures result in lo..hi` (locally or imported across modules);
- `perform` of an effect operation that declares `@ensures result in lo..hi`.

**Passing an unguarded dynamic value is refused with `bounded/unknown`:**

```ospml
// osprey: types=bounded

namespace roundtrip

module Percent
    // @bound p in 0..100
    export scale (p, total) = intDiv (total * p, 100)

    export unguarded total = scale (total, 4)
```

```text
percent.ospml:9:29: bounded/unknown: argument `total` to `scale` has no bound
```

**Branch narrowing and builtins prove exact ranges — and catch wide guards or clamps.** Narrowing with `match total >= 0 && total <= 100`, clamping with `min (max 0 total) 100`, or binding `most = 25` all prove `0..100` and compile. Widen either to `150` and the compiler catches the bug with `bounded/out-of-range`:

```ospml
// osprey: types=bounded

namespace roundtrip

module Percent
    // @bound p in 0..100
    export scale (p, total) = intDiv (total * p, 100)

    export checked total =
        match total >= 0 && total <= 150
            true => scale (total, 4)
            false => 0
```

```text
percent.ospml:11:20: bounded/out-of-range: argument `p` to `scale` is in [0, 150], outside [0, 100]
```

```ospml
// osprey: types=bounded

namespace roundtrip

module Percent
    // @bound p in 0..100
    export scale (p, total) = intDiv (total * p, 100)

    export clamped total = scale (min (max 0 total) 150, total)
```

```text
percent.ospml:9:27: bounded/out-of-range: argument `p` to `scale` is in [0, 150], outside [0, 100]
```

**How to fix `bounded/unknown`:**
1. **Bound the caller's parameter.** Add `// @bound p in 0..100` (or a narrower range) above the calling function so the checker propagates its interval into `scale (p, total)` or `scale (p + 10, total)`.
2. **Guard or clamp at the boundary.** Narrow an unknown input with `match total >= 0 && total <= 100`, or clamp it with `min (max 0 total) 100`, or return it from a helper annotated with `// @ensures result in 0..100`.
3. **Bind an immutable constant.** Module constants and immutable `let` bindings carry their interval (mutable `let` and reassigned bindings drop to unknown).
4. **Produce the value through a promised effect.** Declare `// @ensures result in 0..100` on an effect operation so the checker knows that `scale (perform Ledger.withdraw total, total)` is in range (see [Example 2](#example-2-an-effect-that-promises-its-answer)).

{{ capture("/assets/images/guides/guarantees-unknown-fixed.png", "percent.ospml with a checked function whose match tests total before calling scale (total, 4). Without a bound on total the check is refused with bounded/unknown at line 20; with // @bound total in 0..100 above the function, the same project checks ok.", "A runtime test does not give a value a range; bounding the caller's parameter does.", 1440, 724) }}

## `@bound` syntax, rebinding, and bounding an index

Every rule of the reference checker is also documented in [`src/osprey/packages/bounded/README.md`](https://github.com/Nimblesite/osprey/blob/main/src/osprey/packages/bounded/README.md).

- **Form:** `// @bound param in lo..hi` (or `# @bound param in lo..hi` in Python flavor), placed directly above the function definition.
- **Endpoints:** both ends are inclusive (`0..100` allows `0` and `100`), must be integer literals, and must satisfy `lo <= hi`.
- **Placement:** one parameter per line, alone on its line (never trailing code), lower-case `@bound` (`@Bound` errors).
- **Strict parsing:** a mistyped `@bound`, `@requires` or `@ensures` line, an unknown parameter name, a duplicate bound, or a line above no function is a `bounded/contract` error, never silently ignored as a comment. So is a word one slip from a contract word (`@bounds`, `@require`, `@ensure`), and a contract line inside a doc or block comment (`/// @bound p in 0..100`), which nothing would check. In a module with no `types=` header no checker reads the line, so the compiler warns once for the module; `// osprey: types=hm` says that is intended.

**Rebinding a bounded parameter is refused.** Reassigning or shadowing the bounded name inside the function body raises `bounded/contract` and drops the parameter's bound for the whole function:

```ospml
// osprey: types=bounded

namespace roundtrip

module Percent
    // @bound p in 0..100
    export scale (p, total) = intDiv (total * p, 100)

    // @bound p in 0..100
    export shadowed (p, total) =
        p = 50
        scale (p, total)
```

```text
percent.ospml:9:4: bounded/contract: `shadowed` binds `p` again, so `@bound p` cannot hold for its whole body. Rename the inner `p`.
bounded/unknown: argument `p` to `scale` has no bound
```

In an effect handler arm, binding the arm's parameter name again (with `let`, a pattern, or a lambda) likewise drops that parameter's bound for the arm. Use a fresh inner name instead.

**Bounding an index.** Endpoints must be integer literals, so you cannot write `0..length items`:

```ospml
// osprey: types=bounded

namespace roundtrip

module Percent
    // @bound i in 0..length items
    export pick (i, items) = i
```

```text
percent.ospml:6:4: bounded/contract: `@bound i in 0..length items` needs an integer literal at each end. Write both ends as numbers, as in `@bound p in 0..100`.
```

Writing `0..9223372036854775807` only says "not negative" — it does not prove `i < length items`. For fixed-size tables whose size is known at compile time, write the literal upper bound (such as `0..15`). For dynamic lists or arrays, do not fake an upper bound with `INT64_MAX`; use `listGet` and handle its `Option` or `Result` explicitly.

## Using guarantees in a multi-module project

When a `// osprey: types=bounded` module is accepted, it exports its `@bound`, `@ensures` and exported integer constant facts to the compiler. Every module that imports it — including ordinary `hm` callers and other packages in a workspace — is checked against those facts before code generation:

```ospml
namespace roundtrip

import roundtrip::Percent

// The erased `Percent` is ordinary `int` code whose arithmetic still asks for
// a policy, so the entry point supplies one ([ARITH-EFFECT]).
main () = print (try "scale 50 200 = ${toString (Percent::scale (50, 200))}\nhalf 200 = ${toString (Percent::half 200)}\nquarter 200 = ${toString (Percent::quarter 200)}" ?: "arithmetic fault")
```

Change `50` to `5000` in `main.ospml` and the build fails at the call site:

```text
main.ospml:7:49: bounded/out-of-range: argument `p` to `Percent::scale` is in [5000, 5000], outside [0, 100]
```

Callers in ordinary `hm` modules can satisfy a callee's `@bound` with literals, exported bounded constants, `@ensures` helpers, builtins with a known range (`min`/`max` clamping, `bitAnd`, `intDiv`), or narrowed `if`/`match` guards.

## Example 2: an effect that promises its answer

A ledger answers how much of a withdrawal it allows, as a percentage. A till takes at most 100 at a time and hands back at most 10. Say so once, above each operation:

```ospml
// osprey: types=bounded

namespace roundtrip

module Vault
    export effect Ledger
        // @ensures result in 0..100
        withdraw : int => int

    effect Till
        // @requires amount in 0..100
        // @ensures result in 0..10
        take : int => int

    // @bound p in 0..100
    export scale (p, total) = intDiv (total * p, 100)

    // What `Ledger.withdraw` answers is a percentage, so `scale` accepts it.
    export share total = scale (perform Ledger.withdraw total, total)

    export quarter total =
        handle Ledger
            withdraw _wanted => 25
        share total
```

`@requires` is what every `perform` must pass in; `@ensures` is what every handler must answer. `share` never checks its own input: the `@ensures` line on `Ledger.withdraw` is the proof that `scale` gets a percentage. `quarter 200` prints `quarter 200 = 50`.

Now break each promise. A handler that answers 250:

```text
vault.ospml:35:12: bounded/out-of-range: the answer of `Ledger.withdraw` is in [250, 250], outside [0, 100]
```

A caller that can pass up to 101 to the till:

```text
vault.ospml:31:26: bounded/out-of-range: argument `amount + 51` to `Till.take` is in [51, 101], outside [0, 100]
```

A caller whose argument has no known range is refused too, never assumed safe:

```text
vault.ospml:31:26: bounded/unknown: argument `amount + 50` to `Till.take` has no bound
```

{{ capture("/assets/images/guides/contracts-effect-promises.png", "The Vault module in vault.ospml: the Ledger and Till effects with their @ensures and @requires lines, then scale, share, tithe and quarter. The terminal runs the project, then checks three copies with one line changed: each is refused with bounded/out-of-range or bounded/unknown at line 35 or 31.", "The example and three copies with one line changed: each is refused at the line that broke the promise.", 1440, 870) }}

The same rules hold for `handler` values, for the value a `control once` arm resumes with, and for every `perform`. An abort arm answers the whole region, not the performer, so `@ensures` does not bind it.

## Example 3: handlers cannot slip past the check

An `@ensures` promise is only as strong as the handlers that answer it. So an effect with a guarantee is **guarded**: only a module checked by the same discipline may install a handler for it. Writing one in an ordinary module stops the build:

```ospml
namespace roundtrip

import roundtrip::Vault

// An unchecked handler would answer outside the bound `Vault::share` relies on.
main () =
    handle Vault::Ledger
        withdraw _wanted => 9999
    print (try "share 200 = ${toString (Vault::share 200)}" ?: "arithmetic fault")
```

```text
main.ospml:7:4: Cannot install a handler for effect 'Vault::Ledger' in an 'hm' module because 'Vault::Ledger' requires discipline 'bounded'. Add '// osprey: types=bounded' to this module or move the handler into a 'bounded' module.
```

{{ capture("/assets/images/guides/guarantees-guarded-handler.png", "main.ospml, an ordinary hm module, installs a handler for Vault::Ledger that answers 9999. The terminal runs the checked vault project, which prints its four results, then the guarded copy, which the compiler refuses at line 7, column 4 because the effect requires discipline bounded.", "A test double that breaks the promise never builds, so no test can pass against it.", 1440, 587) }}

The guard covers `handle`, `handler` and `handle ... as` capabilities in the Default, ML and Python flavors. This is what makes guarantees useful for testing: every stub you write is held to the same promise as production.

## Property tests, for what is not guaranteed yet

Most promises are not integer ranges yet: "decoding what you encoded gives it back", "the list stays sorted". For those, `@osprey/prop` generates inputs, runs a property over them and, when one fails, shrinks it to the smallest failing input, in the style of [Hypothesis](https://hypothesis.works/):

```ospml
cfg = Prop::fastPreProofConfig ()
match Prop::check (cfg, Gen::intIn (0, 20), \x => "${x}", \x => x < 10)
    Prop::Falsified c => print c.witness
    _ => print "missed"
```

```text
10
```

It found a failure somewhere in 0..20 and reduced it to `10`, the boundary. Each check returns `Passed`, `Falsified` with the shrunk witness, or `Vacuous` when a precondition discarded every trial, so a test that never ran cannot pass silently.

- `Prop::checkLaw (cfg, gen, when, law, show)` tests an equation, such as a planned `@law` line, over every generated input that meets `when`.
- `Prop::checkModel` runs random command sequences against a model and the real system, and shrinks a diverging sequence.
- `Prop::fuzz` mutates a corpus of inputs, weighted toward new behaviour.

Runs are deterministic: the same seed gives the same inputs under GC and ARC. The package's own suite plants 20 real bugs, from integer overflow to a ring buffer that drifts, and fails unless every one is caught and shrunk.

{{ capture("/assets/images/guides/contracts-planted-bugs.png", "assertCaught in planted_bugs.ospml: a falsified property must be found within 300 trials, shrunk within 300 steps and give the expected witness; a property that passes or runs no trial fails the test. The terminal runs osprey test on the package: 24 tests pass, 20 of them named planted bugs.", "The suite of @osprey/prop: a planted bug that is not caught and shrunk fails its test.", 1440, 1031) }}

When a promise becomes a guarantee, the property test stays: it finds a wrong promise in milliseconds, before the checker spends any effort on it.

## What is proved about the checker

A guarantee checker that is wrong lets bad programs through. The rules `bounded` uses are proved in Lean and replayed in Osprey's own proof kernel under GC, ARC and WebAssembly: the interval arithmetic (adding, subtracting and multiplying ranges, and refusing on overflow) in [BoundedIntervals.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/BoundedIntervals.lean), and what a comparison tells the checker in [BoundedNarrowing.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/BoundedNarrowing.lean). The shipped checker must give the same answer as those proved rules in 8,329 cases. Its **compiled code** is checked on chosen inputs too: the LLVM IR the compiler emits for those functions is translated to Lean and run there, the method described in [how proofs check code](/docs/proofs/how-proofs-check-code/). Five deliberate bugs planted in the checker's source must each be caught by a failing proof, or CI goes red.

What is not proved yet: that the emitted code matches the model for *every* 64-bit input. Today it is checked on chosen inputs and against those planted bugs.

## Limits today

- A range is the only promise; record field reads, mutable bindings, list elements, non-linear relations (`a < b` between two variables without known bounds), and calls without `@ensures` drop to `bounded/unknown` and are refused.
- An exported effect may promise its answer (`@ensures`) but not demand its input (`@requires`): callers outside the module are not checked for effect `@requires` yet.

## Editors

`@requires`, `@ensures`, `@bound`, `@law` and the other annotation keywords are coloured as code, not comments, in VS Code: in the Default and ML flavors, and at the start of a line in Python, TypeScript and Dart files.

## What is planned

- **Any condition on a function** (`@requires n > 0`, `@ensures result == ...`), proved by Osprey's kernel or refuted with a shrunk counterexample, with the demands a body needs inferred like effects: [spec 0058](/spec/0058-contractsandverifiedcode/).
- **Laws** (`@law decode(encode(v)) == Success(v)`), each one a theorem, a property test and documentation at once, and proved for every handler of an effect.
- **Whole-program facts**, such as "network input never reaches foreign code unchecked", derived by a Datalog engine whose every answer the kernel checks: [spec 0059](/spec/0059-certifieddatalogfacts/).

## Try it

The examples above, and the versions the checker must refuse, are in [`src/osprey/examples/disciplines/`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/disciplines) and run in CI:

```bash
osprey src/osprey/examples/disciplines/bounded_effects_roundtrip --run --memory=gc
osprey test src/osprey/packages/prop/tests --memory=gc
```

## Next

- [Testing](/docs/testing/): unit tests with test handlers, which guarantees keep honest.
- [Hunt for bugs](/docs/hunt/): let a solver search for crashing inputs.
- [Formal verification](/docs/proofs/formal-verification/): what proving compiled code means.
- [Dependent types and type disciplines](/docs/proofs/dependent-types/): how a module picks the `bounded` checker.
