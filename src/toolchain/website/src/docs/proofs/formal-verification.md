---
layout: page
title: Formal Verification
description: "What formal verification is, where Osprey stands today, and what a proof must do before Osprey counts it. Compare a function that frees memory correctly with three broken versions."
permalink: /docs/proofs/formal-verification/
---

{% from "native-capture.njk" import capture %}

## Where Osprey stands today

**Nothing in Osprey's compiler, its C runtime or the code it emits counts as proven.** That code is tested.

The repository holds many Lean theorems about compiled Osprey code. They are **explanatory**: they show what a proof could look like, and they are not evidence that the code is right. A theorem counts only when it meets every condition under [what makes a proof count](#what-makes-a-proof-count).

Osprey's own [proof kernel](/docs/proofs/#where-it-stands) works, and it checks theorems that you write or import. That is a different thing from a proof about Osprey itself.

## What formal verification means

Every piece of code makes a promise. A sort function promises its output is in order. A bank transfer promises that money is neither created nor lost. Formal verification takes such a promise, writes it down exactly, and has a computer check an argument that the code always keeps it.

- **Specification.** The promise, written exactly. "Moving the pan dial never changes the track's loudness" is a specification.
- **Theorem.** The specification written in a language a computer can read.
- **Proof.** The step-by-step argument that the code meets the theorem, written so that a computer can check it.
- **Proof checker.** A small program that checks every step of a proof. If one step does not follow, the checker refuses the whole proof. A checker is kept small so that people can trust it, and its trusted core is called the **kernel**.
- **Lean.** A widely used proof checker and programming language, created by Leonardo de Moura ([Lean](https://lean-lang.org/)). Osprey writes its theorems and proofs in Lean. Osprey also has its own [Lean-compatible kernel](/docs/proofs/#where-it-stands), written in Osprey, which can check proofs exported from Lean.
- **Assumption.** A fact the proof takes as given, such as "adding numbers in either order gives the same answer". A proof is only as sound as its assumptions. An assumption that the real code breaks makes the proof worthless.

{{ capture("/assets/images/guides/proof-workbench-commutativity.png", "The Osprey Proof Workbench showing the theorem p ∧ q → q ∧ p, its five-step proof, the hypotheses hp : p and hq : q, and the badge Checked by the Osprey kernel.", "All of these ideas on one screen: the theorem p ∧ q → q ∧ p, its five-step proof, and the badge saying Osprey's kernel checked every step.", 1356, 820) }}

## Why it raises software quality

A test runs code on inputs someone picked and checks the answers. Ten tests try ten inputs. Code can still fail on the eleventh input, on an empty list or on a value nobody thought to try. As Edsger Dijkstra wrote, "Program testing can be used to show the presence of bugs, but never to show their absence" ([EWD249](https://www.cs.utexas.edu/~EWD/ewd02xx/EWD249.PDF)).

A proof covers every input allowed by its assumptions. It says nothing about anything else: a proof about the items of a list doesn't tell you how fast an append runs. The idea goes back to Tony Hoare's 1969 paper [An axiomatic basis for computer programming](https://doi.org/10.1145/363235.363259).

A proof also covers only what its theorem says, so proven code still needs tests.

## What makes a proof count

A green tick on a proof that enforces nothing is worse than no proof. Osprey counts a theorem only when all of this holds:

1. **It is about the code that ships.** Either the code is generated from the proven definition, or the theorem is about the instructions the compiler really emitted. A copy written by hand doesn't count.
2. **It covers every input it claims.** A theorem about chosen inputs says no more than a test of those inputs.
3. **Its assumptions are checked** against the real code.
4. **It fails when the code is broken.** Change the shipped code so that it misbehaves, and the proof has to fail.
5. **Two reviewers signed it.** Neither wrote it, and each brings their own way to break the code.

Everything else is explanatory. [AGENTS.md](https://github.com/Nimblesite/osprey/blob/main/AGENTS.md) holds the full rule.

Not every proof in the repository is about real code. Some only explain a design. Those carry a warning, never run as checks and count for nothing ([the rules](/spec/proofguard/)).

**No automatic check judges a proof today.** The build fails when Lean refuses a proof, but nothing in it tells a real proof from an empty one. [MutantKit](https://github.com/Nimblesite/mutantkit), which breaks the code and expects the proof to fail, is still being added to the build.

## Not only for maths formulas

Many people believe formal verification only suits maths formulas: code that takes numbers and returns numbers, with no memory and no side effects. It can also describe how compiled instructions handle memory. This example shows how, and why it doesn't count yet.

### The problem: giving memory back

When a program builds a list, it borrows a piece of the computer's memory to hold it. When the list is no longer needed, the program must give that memory back, which is called **freeing** it. Three mistakes are common:

- **Leak:** the memory is never freed, so the program slowly uses more and more.
- **Double free:** the same memory is freed twice. This can crash the program or let an attacker take control.
- **Use after free:** the program frees memory and then reads it anyway, which gets garbage or leaks secrets.

These mistakes cause many of the security holes found in software written in C and C++. In Osprey's ownership mode (`--memory=ownership`), the **compiler**, the program that turns Osprey code into instructions the computer runs, decides where every free goes. You never write one. That removes the human mistake, but now you have to trust the compiler. [Tests](/docs/memory/#how-memory-safety-is-checked) are what check it today.

### The code and what the compiler produces

Take this function from [single_owner.test.osp](https://github.com/Nimblesite/osprey/blob/main/src/osprey/tests/regressions/ownership/single_owner.test.osp):

```osprey
fn grow(xs, x) = listAppend(xs, x)
```

```osprey-ml
grow (xs, x) = listAppend (xs, x)
```

`grow` builds a new list from the old list `xs` with the item `x` on the end. The old list is then no longer needed, so it must be freed exactly once, and only after the new list exists.

The compiler turns this into **LLVM IR**, the compiler's last readable step before machine code ([LLVM's description](https://llvm.org/docs/LangRef.html)):

```llvm
%r0 = call i8* @osprey_list_append_take(i8* %$p0, i64 %$p1, i32 0)
ret i8* %r0
```

Line by line: build the new list and give up the old one, then return the new list. This append also frees the list it is given.

### The rules and the promise

A translator writes those instructions out in Lean, and Lean runs them by a [model of LLVM and of memory](https://github.com/Nimblesite/osprey/tree/main/src/toolchain/benchmarks/proof/tools/LlvmSubset). In that model, a run stops with an error if it reads or frees memory that was already freed. The promise looks like this:

```lean
theorem growScalar (xs : List Val) (x : Int) :
    Answers 4 Emitted.«grow(ptr,i64)» [.ptr 0 0, .int x] (oneList xs false)
      ⟨some (.list (xs ++ [.int x]) false false), [.list (xs ++ [.int x]) false false], 1⟩ :=
  answers_by_ledger seen (holding_good _ St.empty_good) (by kernel_rfl)
```

In plain words: for any list `xs` and any number `x`, run the instructions for `grow`. The run ends without an error and returns `xs` with `x` on the end. That list is the only thing still alive, and `1` piece of memory was freed.

Lean accepts the theorem for the original and rejects three broken versions:

{% include "proof-trace.njk" %}

[Follow the example step by step](/docs/proofs/how-proofs-check-code/).

Researchers have shown that memory handling can be proven: John Reynolds with [separation logic](https://doi.org/10.1109/LICS.2002.1029817), a way of reasoning about who owns which piece of memory, and Ralf Jung and colleagues with [RustBelt](https://plv.mpi-sws.org/rustbelt/) for the Rust language. [Vellvm](https://github.com/vellvm/vellvm) ([Zhao, Zdancewic and colleagues](https://doi.org/10.1145/2103656.2103709)) gave LLVM's instructions an exact meaning that proofs can use.

## Audio synthesis

[Perception](https://perceptionsynth.studio/), the music studio written in Osprey, has Lean theorems about the formulas behind its sound. They live in [Perception's own repository](https://github.com/Nimblesite/perception) and have not been through the checks above, so nothing on this page counts them as proven.

{% videoPlayer "prism-daw-editing", true %}

## What comes next

There are two ways to a proof that counts:

- **Generate the code from its proof.** Write a rule once in Lean, prove it there, and print the Rust or C that ships from that definition. Some of the compiler's arithmetic is already generated this way. Its theorems still have to pass every check above.
- **Prove the emitted instructions.** [IR to Lean](/spec/irtolean/) reads the compiler's real output with LLVM's own tools and translates it. Its model of the C runtime is written by hand and still differs from the real one, for example when memory runs out. That has to be fixed first.

The model is tested against the real thing: about 265,000 cases against LLVM and about 610,000 calls against the runtime. Those are tests, not proofs. The [delivery plan](https://github.com/Nimblesite/osprey/blob/main/docs/plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#proofs-about-the-compilers-output-ir-lean) lists the work.

## Mathematics too

Proof checkers are now used at the frontier of mathematics. OpenAI published its solution to a Navier-Stokes problem, about the equations of how water and air flow, together with a Lean version of the proof. Mathlib, Lean's shared library of checked mathematics, states the Riemann hypothesis exactly, so a future proof of it could be checked by machine. Osprey's kernel already checks selected Lean results: see [the Mathlib port](/docs/proofs/#where-it-stands) and [the Navier-Stokes film](/docs/proofs/videos/navier-stokes-proof/).

{{ capture("/assets/images/guides/mathlib-check.png", "Recorded Mathlib tutorial: inspect a real check and its result; the Mathlib port guide distinguishes imported certificates from independent operation.", "Recorded Mathlib tutorial: Osprey's kernel checks a real Mathlib result and shows the outcome.", 1920, 1080) }}

{{ capture("/assets/images/guides/mathlib-library.png", "Recorded Mathlib tutorial: browse the library and retain the displayed assumptions and verification context.", "Osprey's Mathlib library view: each imported result keeps its assumptions and where it was checked.", 1920, 1080) }}

## See the code

- [Osprey's proof kernel](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/proof/kernel/src)
- [The translator from LLVM's instructions to Lean](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/proof/ir_lean/src) and [the model it uses](https://github.com/Nimblesite/osprey/tree/main/src/toolchain/benchmarks/proof/tools/LlvmSubset)
- [What shipped code still has to be shown to do](https://github.com/Nimblesite/osprey/blob/main/scripts/proof/proof-guard/owed.txt)

## Read more

- [Guarantees](/docs/guarantees/): the everyday end of this spectrum, where you state a range and the compiler holds calls in that module, and every handler, to it without a hand-written proof.
- [Theorem Proving in Lean 4](https://lean-lang.org/theorem_proving_in_lean4/) and [Functional Programming in Lean](https://lean-lang.org/functional_programming_in_lean/), the free official Lean books.
- [Software Foundations](https://softwarefoundations.cis.upenn.edu/), by Benjamin Pierce and colleagues, a free course on proving programs correct.
- [The Lean 4 Theorem Prover and Programming Language](https://doi.org/10.1007/978-3-030-79876-5_37), by Leonardo de Moura and Sebastian Ullrich.
- [Formal verification of a realistic compiler](https://xavierleroy.org/publi/compcert-CACM.pdf), by Xavier Leroy, the story of CompCert.
- [seL4: formal verification of an OS kernel](https://doi.org/10.1145/1629575.1629596), by Gerwin Klein and colleagues.
