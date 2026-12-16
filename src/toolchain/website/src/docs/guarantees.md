---
layout: page
title: "Guarantees: ranges the compiler checks inside a module"
description: "Write a promise above a function or an effect, such as 'p is between 0 and 100', and the compiler refuses calls in that module, and handlers anywhere, that could break it. How guarantees sit between tests and formal proofs, with property tests for what they cannot cover yet."
permalink: /docs/guarantees/
tags: [testing, guarantees, property-testing, formal-verification, algebraic-effects]
---

{% from "native-capture.njk" import capture %}

**A guarantee is a promise written above your code that the compiler checks for you.** "This percentage is between 0 and 100." "This ledger never hands back more than you asked for." A comment says that and hopes. A test checks it for the inputs you thought of. A guarantee on a function is checked at every call **inside the module that declares it**, and a guarantee on an effect's answer at **every** handler. Both happen before the program runs, and the build stops at the line that could break it.

> **Calls from other modules are not checked yet.** `Percent::scale (5000, 200)` written in another module compiles and runs, even when `scale` promises `0..100` ([#603](https://github.com/Nimblesite/osprey/issues/603)). Until that is fixed, check the value at run time in any exported function that depends on its range.

Guarantees sit on the [Test and ship](/docs/testing/) shelf because they do a tester's job: they catch wrong values. They catch them earlier, at compile time, and for all inputs a promise covers, not only the ones a test picked.

> **Experimental.** Today a guarantee is an integer range, `in lo..hi`, checked by the `bounded` [type discipline](/docs/proofs/dependent-types/). Guarantees with any condition (`n > 0`, `result == ...`) and `@law` equations proved for every input are specified in [spec 0058](/spec/0058-contractsandverifiedcode/) and not built yet. Writers of other languages call these *contracts*, and the annotations use that vocabulary.

## Why it is worth writing one

- **It closes a whole class of bugs, not one case.** A test proves `scale(50, 200)` works. A guarantee proves no call in the module can pass `150`.
- **Test doubles cannot lie.** A promise on an [effect](/docs/effects/) binds every handler: the real bank, a stub and a mock. A test that passes against a stub that breaks the promise is a test of the wrong system; Osprey refuses that stub.
- **Unknown is refused, never assumed.** If the checker cannot work out an argument's range at a call it checks, the call is rejected with `bounded/unknown`. Two things it does not report: a call from another module, and a mistyped `@bound` line, which is ignored ([#605](https://github.com/Nimblesite/osprey/issues/605)).
- **The promise is documentation that cannot drift.** It sits above the code and is checked on every build, so it is never out of date.
- **It costs nothing at run time.** The checker reads the annotations, then erases them. The compiled program is the same code you would have written without them.

## Where guarantees fit: from tests to proofs

Each step below covers more inputs and asks more of the checker. Use the strongest one that reaches your code today.

| Tool | What it checks | Catches a bug | Proves there is none |
| --- | --- | --- | --- |
| [Unit tests](/docs/testing/) | the examples you wrote | for those examples | no |
| [Property tests](#property-tests-for-what-is-not-guaranteed-yet) | hundreds of generated inputs, shrunk to the smallest failure | for inputs it tries | no |
| [Hunt for bugs](/docs/hunt/) | inputs a solver derives to reach each path | for paths it reaches in its budget | no |
| **Guarantees** | calls inside the module, and every handler, against the stated range | before the program runs | yes, for those calls and handlers |
| [Formal verification](/docs/proofs/formal-verification/) | a theorem, checked step by step by a proof kernel | before the program runs | yes, for the theorem |

```mermaid
flowchart LR
    T[Unit tests] -->|more inputs| P[Property tests]
    P -->|every input in range| G[Guarantees]
    G -->|any theorem| F[Formal proofs]
    F -. proves the checker .-> G
```

**How guarantees relate to formal verification.** A guarantee is a small piece of formal verification you get without writing a proof. You state the promise; the checker does the reasoning; a refusal names the line. A full proof can state anything, but someone has to write it. The two meet in the dotted arrow: the checker that enforces guarantees is itself [proved](#the-checker-is-proved-too), so you do not have to trust it blindly. The plan in [spec 0058](/spec/0058-contractsandverifiedcode/) grows guarantees into general conditions whose every acceptance is a proof the same kernel checks, so the line between the two disappears.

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

## The checker is proved too

A guarantee checker that is wrong lets bad programs through. The interval arithmetic `bounded` uses (adding, subtracting and multiplying ranges, and refusing on overflow) is proved in Lean, and those proofs are replayed in Osprey's own proof kernel under GC, ARC and WebAssembly. The checker's **compiled code** is proved as well: the LLVM IR the compiler emits for those functions is translated to Lean and checked, the method described in [how proofs check code](/docs/proofs/how-proofs-check-code/). Five deliberate bugs planted in the checker's source must each be caught by a failing proof, or CI goes red.

What is not proved yet: that the emitted code matches the model for *every* 64-bit input. Today it is checked on chosen inputs and against those planted bugs.

## Limits today

- A range is the only promise; the argument must be a literal, a bounded parameter, or `+`, `-` and `*` of those. Anything else, such as a field or a nested call, is `bounded/unknown` and refused.
- A module checked by `bounded` imports no other module of its own project, and a range is checked only at calls inside its own module.
- An exported effect may promise its answer (`@ensures`) but not demand its input (`@requires`): callers outside the module are not checked yet.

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
