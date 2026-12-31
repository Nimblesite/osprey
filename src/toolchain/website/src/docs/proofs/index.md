---
layout: page
title: Proofs, the Workbench and the Mathlib port
description: "Osprey's Lean-compatible proof kernel, the Proof Workbench and the Mathlib port: what checks today, how to try it, and twelve short films for programmers and mathematicians."
permalink: /docs/proofs/
---

{% from "native-capture.njk" import capture %}

{% videoPlayer "tic-tac-toe-proof", true %}

A proof states a precise claim and supplies evidence a checker can verify. Osprey has a proof kernel written in Osprey, a Workbench for building small arguments, and a port of [Lean](https://lean-lang.org/)'s library of checked mathematics, [Mathlib](https://leanprover-community.github.io/mathlib-overview.html), that already checks real exported proofs. To use proofs inside your own modules, start with [dependent types](/docs/proofs/dependent-types/); for what counts as a proof about compiled code, read [formal verification](/docs/proofs/formal-verification/).

When the work is complete you will be able to:

- check a Lean proof, or all of Mathlib, with Osprey's kernel on native (GC or ARC) and WebAssembly targets;
- author `.lean` proofs in the Proof Workbench and VS Code and get the kernel's verdict;
- use checked theorems alongside ordinary Osprey programs, with every assumption, such as `propext` or `Classical.choice`, kept visible.

## Lean as an oracle

[Lean](https://lean-lang.org/) is the reference while Osprey builds its own proof tools. Osprey's kernel checks proofs exported from Lean, and tests compare its verdicts with Lean's. It decides for itself: Lean accepting a proof is evidence, not permission. The goal is for Osprey to write, check and replay proofs without Lean installed, with Lean kept as an outside check.

Lean can have bugs too. A proof known to be unsound has to be rejected even if some Lean release accepts it; that is a bug in that release, not a flaw in Lean's mathematics.

**Osprey's kernel has had such a bug.** Releases 0.38.0 to 0.51.2 accept a proof of a false statement ([#946](https://github.com/Nimblesite/osprey/issues/946)). The fix is written and not released yet. Until it is, check anything you rely on with Lean as well.

## Where it stands

| Stage | Status |
| --- | --- |
| A Lean-compatible kernel in Osprey | Working. Under 5,000 lines of Osprey under `src/osprey/examples/proof/kernel/`: terms, universes, inductive types, recursors, quotients, literals and reduction. |
| Selected Lean core and research statements | **194 check** on GC, ARC and wasm32, and every corrupted proof and false statement is rejected (table below). |
| The first full Mathlib theorem (Euclid's infinitude of primes) | **Not yet.** It imports, but the check does not finish (details below). |
| All of Mathlib | Not started. It follows once single theorems check. |
| Writing `.lean` proofs and checking them through Osprey (`osprey prove check`) | Not built yet. Stage 1 uses Lean to elaborate and Osprey's kernel to check. Stage 2 removes the Lean executable. |
| Running with no Lean installation at all | Not yet. Today Lean produces the exports, and fresh Lean replay is a development cross-check, not the source of the verdict. |

The [delivery plan](https://github.com/Nimblesite/osprey/blob/main/docs/plans/proofs/proof-kernel-lean-bridge-and-mathlib.md) lists each milestone and its acceptance test.

The [Mathlib films](#mathlib-bridge) show real imported proofs in the native and VS Code Workbench, including natural-number addition and the exact work counter of a doubling loop. The dated corpus totals below describe the wider repository checkpoint; the films do not claim Mathlib coverage.

## How a proof gets checked

Lean elaborates a proof (resolving tactics, notation and implicit arguments) into a plain proof term and exports it. Osprey rebuilds the theorem's dependency environment from an empty start, then checks that the term has exactly the stated type. The kernel decides; Lean's verdict is never copied in.

Every check runs with two controls. A **corrupted proof** keeps the real statement but changes the evidence. A **false statement** keeps the evidence but changes the claim. The kernel must reject both, so a kernel that accepted everything would fail.

{{ capture("/assets/images/guides/mathlib-check.png", "Recorded Mathlib tutorial: inspect a real check and its result; the surrounding guide distinguishes imported certificates from independent operation.", "Recorded Mathlib tutorial: inspect a real check and its result; the surrounding guide distinguishes imported certificates from independent operation.", 1920, 1080) }}

## What already checks

| Corpus | Selected statements | GC, ARC and wasm32 evidence |
| --- | ---: | --- |
| Lean core | 175 | 525 successful root checks; 1,050 rejected proof and statement mutations |
| Recent OpenAI mathematics developments | 17 supporting lemmas | 51 successful root checks; 102 rejected mutations |
| Actual string-constructor proofs | 2 | 6 successful axiom-free checks; 12 rejected mutations |

Together these are 194 selected statements: 582 successful root checks and 1,164 rejections, verified at the **30 October 2026** checkpoint. At that checkpoint the kernel refused mutual, nested and indexed recursors. It accepts them now, and its test suite has no failing case. The counts above have not been taken again since.

- The Lean-core count includes three compatible constructive proofs of the original statements. The three original certificates are still refused at a nested-inductive dependency (`Lean.Syntax`), and an alternative proof does not count as support for the original.
- The OpenAI lemmas are supporting results (infinite stacks, a doubling loop's exact work cost, finite-index injectivity, five-colour orientation), not the headline research theorems. Five use no axioms, ten use `propext` and two use `Quot.sound`.

## Where the Mathlib import stops

The pinned Mathlib commit is `1ccd71f89cbbd82ae7d097723ce1722ca7b01c33` on Lean 4.25.0. The first target is `Nat.exists_infinite_primes`: for every natural number `n` there is a prime `p` with `n ≤ p`.

These figures were measured on 30 October 2026. Their receipt files were working-tree files under `target/proof/` and are not kept in the repository.

- The export is 12,027,058 bytes: 230,909 rows, 19,518 names and 1,551 theorems in the dependency closure.
- Osprey's importer parses all 2,833 declarations in 11.1 seconds.
- Fresh Lean replay of the same module passes in 424 seconds.
- **Osprey's own check does not finish.** GC and ARC both hit the 180-second limit. ARC first crashed on stack depth during recursive weak-head reduction, and a bounded-stack repair removed the crash. The trace stops at `Nat.sqrt.iter.eq_def`.
- That declaration on its own (a 440,178-byte export) checks under ARC in 45.4 seconds, reporting `propext` and `Quot.sound`.

The next step is to make reduction fast enough for the whole Euclid closure on all three backends. After that come the rest of the pinned library, the three refused nested-inductive certificates, and stage 1 authoring.

## Try it

For a small visible example, build the compiler and run:

```sh
target/release/osprey src/osprey/examples/proof/kernel --run --quiet --no-warnings --memory=gc
```

The output includes `checked: Nat.add_comm (export)`, then `rejected: Nat.add_comm (export): type mismatch` for the deliberately corrupted control. Repeat with `--memory=arc` for the other managed backend.

To reproduce the corpus checks from the repository root (they need the pinned Lean toolchain for source validation and fresh replay):

```sh
python3 scripts/proof/proof-openai.py --compiler target/release/osprey
python3 scripts/proof/proof-openai.py --corpus lean-core --compiler target/release/osprey
python3 scripts/proof/test-proof-literals.py
```

The first command expects 51 successful root checks, each accompanied by corrupted-proof and false-statement rejection. The second expects 525 successful root checks and 1,050 rejected mutations. The Unicode command uses the three batch binaries produced by the preceding corpus checks and expects six successful root checks with twelve rejections.

## The Proof Workbench

The Proof Workbench lets you build an argument and see what each step establishes: the document holds your statement and working, and the goal pane shows your assumptions and what is still needed. A Checked verdict requires the shared Osprey kernel to accept the proof. The Workbench is an Osprey Native application; build and run it from [its source in Osprey Native](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/packages/workbench).

- **Write mathematics, never English.** Type `p ∧ q → q ∧ p`, or use the formula keys and backslash abbreviations such as `\and` and `\to`. An English sentence such as `p implies q` is reported as unfinished, never read as a proof.
- **Lessons.** Open **Lessons**, read the introduction, then submit the requested formula; the kernel decides whether it is the same proposition, and hints appear after unsuccessful submissions.
- **Library.** Choose a bundled library and a theorem; the app checks its export through the kernel and shows its statement and assumptions. `Nat.add_comm` has no axioms in its recorded dependency closure.

The films show the layout recorded during production, including some freehand board controls. The supported workflow uses typed formulas and proof steps; the films do not demonstrate handwriting recognition.

## Watch

Each film runs about two to three minutes, with English captions, seekable chapters and a full transcript. Watch in this order, or choose a topic below.

| Topic | Programmer version | Mathematics version |
| --- | --- | --- |
{% for id, topic in proofTopics %}| {{ loop.index }}. [{{ topic.title }}](#{{ id }}) | [Watch](/docs/proofs/videos/{{ id }}/) | [Watch](/docs/proofs/videos/{{ id }}-math/) |
{% endfor %}

{% for id, topic in proofTopics %}
<h2 id="{{ id }}">{{ topic.title }}</h2>

{{ topic.intro }}

[For programmers](/docs/proofs/videos/{{ id }}/) · [For mathematicians](/docs/proofs/videos/{{ id }}-math/)

### For programmers

{% videoPlayer id, true %}

### For mathematicians

{% videoPlayer id + "-math", true %}

{{ topic.detail }}
{% endfor %}

The flow demonstration supplies numerical evidence; it does not claim a formal Navier-Stokes proof. The Navier-Stokes lesson credits OpenAI's published solution: on 8 September 2026 an internal system produced an analytical proof, formalized in Lean, that a smooth fluid initially at rest under a smooth force develops a finite-time singularity while its energy stays finite ([source](https://openai.com/index/navier-stokes-solution/)). That is a forced result, not a claim about every unforced flow, and Osprey checks seventeen supporting lemmas from the pinned `openai/math` sources, not that proof.

## What this does not claim

- None of these proofs is about Osprey's own code, which is [tested, not proven](/docs/proofs/formal-verification/#where-osprey-stands-today). Checking imported proofs does not prove an Osprey application correct either, and an imported certificate is not a proof written in Osprey.
- The kernel's small built-in proof surface (identity, implication transitivity, a universal statement) is an exercise. Authored proofs are planned as `.lean` files.

## Inspect the evidence

- [What is a proof, and how does it check Osprey code?](/docs/proofs/how-proofs-check-code/): one example, from the compiler's output to the kernel's check, and why it doesn't count yet
- [Dependent types specification](/spec/0049-dependenttypesandproofs/) and [proof kernel and Lean bridge specification](/spec/0055-proofkernelandleanbridge/)
- [Delivery plan and milestones](https://github.com/Nimblesite/osprey/blob/main/docs/plans/proofs/proof-kernel-lean-bridge-and-mathlib.md)
- [OpenAI sources, exact statements, pins and licences](https://github.com/Nimblesite/osprey/blob/main/src/osprey/examples/proof/openai/corpus.json)
- [Lean-core corpus](https://github.com/Nimblesite/osprey/blob/main/src/osprey/examples/proof/lean-core/corpus.json) and [compatible proof manifest](https://github.com/Nimblesite/osprey/blob/main/src/osprey/examples/proof/lean-core/compatible.json)
- [Source/export/replay checker](https://github.com/Nimblesite/osprey/blob/main/scripts/proof/proof-openai.py)
- [Kernel source](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/proof/kernel/src)
