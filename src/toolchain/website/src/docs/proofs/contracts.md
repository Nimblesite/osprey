---
layout: page
title: Contracts and property tests in Osprey
description: "State what an effect operation accepts and answers, have the compiler refuse every caller and handler that breaks it, and test the rest with shrinking property tests. What Osprey checks today, and what is planned."
permalink: /docs/proofs/contracts/
---

{% from "native-capture.njk" import capture %}

A **contract** is a promise written next to code: what a function or an effect operation accepts, and what it gives back. A comment states the promise; a contract is *checked*. If any caller can pass a value outside the promise, or any handler can answer with one, the build stops before the program runs.

Osprey checks contracts on **effects**, the typed boundaries between your logic and the outside world, so a promise holds no matter which handler you plug in: the real ledger, a test double, or a GPU. This is part of what makes Osprey safe: no part can break the promise another part relies on.

> **Experimental.** Contracts are checked today for integer ranges, by the `bounded` type discipline. General `@requires` and `@ensures` predicates, `@law` proofs and the `@osprey/contracts` checker are specified in [spec 0058](/spec/0058-contractsandverifiedcode/) and not built yet.

## Example 1: an effect that promises its answer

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

`share` never checks its own input: the `@ensures` line on `Ledger.withdraw` is the proof that `scale` gets a percentage. `quarter 200` prints `quarter 200 = 50`.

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

## Example 2: handlers cannot slip past the check

An `@ensures` promise is only as strong as the handlers that answer it. So an effect with a contract is **guarded**: only a module checked by the same discipline may install a handler for it. Writing one in an ordinary module stops the build:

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

The guard covers `handle`, `handler` and `handle ... as` capabilities in the Default, ML and Python flavors.

## Example 3: property tests that shrink

What the checker cannot prove yet, you can still hammer. `@osprey/prop` generates inputs, runs a property over them and, when one fails, shrinks it to the smallest failing input, Hypothesis-style:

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

- `Prop::checkLaw (cfg, gen, when, law, show)` tests an equation, such as a `@law` line, over every generated input that meets `when`.
- `Prop::checkModel` runs random command sequences against a model and the real system, and shrinks a diverging sequence.
- `Prop::fuzz` mutates a corpus of inputs, weighted toward new behaviour.

Runs are deterministic: the same seed gives the same inputs under GC and ARC. The package's own suite plants 20 real bugs, from integer overflow to a ring buffer that drifts, and fails unless every one is caught and shrunk.

{{ capture("/assets/images/guides/contracts-planted-bugs.png", "assertCaught in planted_bugs.ospml: a falsified property must be found within 300 trials, shrunk within 300 steps and give the expected witness; a property that passes or runs no trial fails the test. The terminal runs osprey test on the package: 24 tests pass, 20 of them named planted bugs.", "The suite of @osprey/prop: a planted bug that is not caught and shrunk fails its test.", 1440, 1031) }}

## The checker is proved too

A contract checker that is wrong lets bad programs through. The interval arithmetic `bounded` uses (adding, subtracting and multiplying ranges, and refusing on overflow) is proved in Lean, and those proofs are replayed in Osprey's own proof kernel under GC, ARC and WebAssembly. The checker's **compiled code** is proved as well: the LLVM IR the compiler emits for those functions is translated to Lean and checked, the method described in [how proofs check code](/docs/proofs/how-proofs-check-code/). Five deliberate bugs planted in the checker's source must each be caught by a failing proof, or CI goes red.

What is not proved yet: that the emitted code matches the model for *every* 64-bit input. Today it is checked on chosen inputs and against those planted bugs.

## Editors see contracts as code

`@requires`, `@ensures`, `@bound`, `@law` and the other contract keywords are coloured as code, not comments, in VS Code: in the Default and ML flavors, and at the start of a line in Python, TypeScript and Dart files.

## What is planned

- **Contracts on functions** with full predicates (`@requires n > 0`, `@ensures result == ...`), proved by Osprey's kernel or refuted with a counterexample: [spec 0058](/spec/0058-contractsandverifiedcode/).
- **Laws** (`@law`) proved for every handler of an effect, not only tested.
- **Whole-program facts**, such as "network input never reaches foreign code unchecked", derived by a Datalog engine whose every answer the kernel checks: [spec 0059](/spec/0059-certifieddatalogfacts/).

## Try it

The examples above, and the versions the checker must reject, are in [`src/osprey/examples/disciplines/`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/disciplines) and run in CI:

```bash
osprey src/osprey/examples/disciplines/bounded_effects_roundtrip --run --memory=gc
osprey test src/osprey/packages/prop/tests --memory=gc
```

## Next

- [Dependent types and type disciplines](/docs/proofs/dependent-types/): how a module picks the `bounded` checker.
- [Formal verification](/docs/proofs/formal-verification/): what proving compiled code means.
- [Algebraic effects](/docs/effects/): the boundaries contracts attach to.
