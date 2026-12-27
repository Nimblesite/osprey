---
layout: page
title: Formal Verification
description: "See how Osprey checks the instructions that append an item to a list. Compare the proof with three memory errors and follow the argument in Lean."
permalink: /docs/proofs/formal-verification/
---

{% from "native-capture.njk" import capture %}

When you append an item to a list, when is it safe to free the old list? Osprey’s compiler makes that decision in ownership mode. A proof checks its answer for **every input list** to the function `grow`.

Compare the instructions the compiler produced with three ways to break them.

{% include "proof-trace.njk" %}

[Follow the proof step by step](/docs/proofs/how-proofs-check-code/) to see how Lean checks the instructions against a model of memory. This example covers `grow` under that model. Verification of the full compiler and runtime is still experimental.

## What formal verification means

Every piece of code makes a promise. A sort function promises its output is in order. A bank transfer promises that money is neither created nor lost. Formal verification takes such a promise, writes it down exactly, and has a computer check an argument that the code always keeps it.

Each idea below appears on this page.

- **Specification.** The promise, written exactly. "Moving the pan dial never changes the track's loudness" is a specification.
- **Theorem.** The specification written in a language a computer can read.
- **Proof.** The step-by-step argument that the code meets the theorem, written so that a computer can check it.
- **Proof checker.** A small program that checks every step of a proof. If one step does not follow, the checker refuses the whole proof. A checker is kept small so that people can trust it, and its trusted core is called the **kernel**.
- **Lean.** A widely used proof checker and programming language, created by Leonardo de Moura ([Lean](https://lean-lang.org/)). Osprey writes its theorems and proofs in Lean. Osprey also has its own [Lean-compatible kernel](/docs/proofs/#where-it-stands), written in Osprey, which checks the same proofs a second time.
- **Assumption.** A fact the proof takes as given, such as "adding numbers in either order gives the same answer". A proof is only as sound as its assumptions, so Osprey writes every one into the theorem where you can read it.

{{ capture("/assets/images/guides/proof-workbench-commutativity.png", "The Osprey Proof Workbench showing the theorem p ∧ q → q ∧ p, its five-step proof, the hypotheses hp : p and hq : q, and the badge Checked by the Osprey kernel.", "All of these ideas on one screen: the theorem p ∧ q → q ∧ p, its five-step proof, and the badge saying Osprey's kernel checked every step.", 1356, 820) }}

## Why it raises software quality

A test runs code on inputs someone picked and checks the answers. Ten tests try ten inputs. Code can still fail on the eleventh input, on an empty list or on a value nobody thought to try. As Edsger Dijkstra wrote, "Program testing can be used to show the presence of bugs, but never to show their absence" ([EWD249](https://www.cs.utexas.edu/~EWD/ewd02xx/EWD249.PDF)).

A proof covers every input allowed by its assumptions. For example, the list proof covers every list length, but says nothing about how fast the append runs. The idea goes back to Tony Hoare's 1969 paper [An axiomatic basis for computer programming](https://doi.org/10.1145/363235.363259).

Osprey checks the proof again when the code changes. If the compiler starts freeing the old list too soon, the proof fails even if a test happens to return the expected list.

Osprey still runs tests, because a proof covers only what its theorem says. A proof about loudness says nothing about speed or about how the screen looks.

## How Osprey proves real code

Every proof on this page follows the same five steps:

1. **Take the real code.** The proof reads the code Osprey actually ships or compiles. Nobody copies it by hand, so a proof cannot pass against an out-of-date copy.
2. **Write the rules.** These describe what the computer does, such as how memory behaves.
3. **State the promise** as a theorem.
4. **Check it** with Lean and with Osprey's own kernel.
5. **Break it on purpose.** The checks change the code in small, deliberate ways, such as deleting a line or changing one digit, and require the proof to fail every time. A proof that still passes against broken code would be proving nothing about that code.

Not every proof in the repository is about real code. Some only explain a design. A tool works out which ones from what each proof depends on, and never from its label. Those proofs carry a warning, never run as checks and count for nothing ([how the tool decides](/spec/proofguard/)).

## Not only for maths formulas

Many people believe formal verification only suits maths formulas: code that takes numbers and returns numbers, with no memory and no side effects. Osprey proves facts about the low-level instructions its compiler produces, including how they handle memory ([one of the proof files](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedOwnership.lean)).

### The problem: giving memory back

When a program builds a list, it borrows a piece of the computer's memory to hold it. When the list is no longer needed, the program must give that memory back, which is called **freeing** it. Three mistakes are common:

- **Leak:** the memory is never freed, so the program slowly uses more and more.
- **Double free:** the same memory is freed twice. This can crash the program or let an attacker take control.
- **Use after free:** the program frees memory and then reads it anyway, which gets garbage or leaks secrets.

These mistakes cause many of the security holes found in software written in C and C++. In Osprey's ownership mode (`--memory=ownership`), the **compiler**, the program that turns Osprey code into instructions the computer runs, decides where every free goes. You never write one. That removes the human mistake, but now you have to trust the compiler. The proof is how Osprey checks the compiler's work.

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

A translator reads those instructions through LLVM's own importer and writes them out in Lean every time the proofs run. Lean then runs them by the rules of LLVM and of memory ([LlvmSubset](https://github.com/Nimblesite/osprey/tree/main/src/toolchain/benchmarks/proof/tools/LlvmSubset)). The run stops with an error if code reads or frees memory that was already freed. This is the promise, from [EmittedOwnership.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedOwnership.lean):

```lean
theorem growScalar (xs : List Val) (x : Int) :
    Answers 4 Emitted.«grow(ptr,i64)» [.ptr 0 0, .int x] (oneList xs false)
      ⟨some (.list (xs ++ [.int x]) false false), [.list (xs ++ [.int x]) false false], 1⟩ :=
  answers_by_ledger seen (holding_good _ St.empty_good) (by kernel_rfl)
```

In plain words: for **any** list `xs` and **any** number `x`, start with `xs` in memory and run the compiler's instructions for `grow`. The run ends without an error and returns `xs` with `x` on the end. That list is the only thing still alive, and `1` piece of memory was freed. `by kernel_rfl` tells Lean to work through the steps itself and compare the result. Lean does that without knowing what is in the list, so the answer holds for every list.

What the append does is C code in Osprey's runtime. The rules describe it by hand, and CI compares that description with the real runtime on [about 610,000 calls](/spec/irtolean/).

As the deliberate breakages, the checks take away the free, free twice and free too early. Lean must refuse every version, and it does. [Proofs and memory ownership, step by step](/docs/proofs/how-proofs-check-code/) walks through this proof in more detail. The compiler's borrow checker itself is tested, not proved.

Researchers have shown before that memory handling can be proved: John Reynolds with [separation logic](https://doi.org/10.1109/LICS.2002.1029817), a way of reasoning about who owns which piece of memory, and Ralf Jung and colleagues with [RustBelt](https://plv.mpi-sws.org/rustbelt/) for the Rust language. Osprey checks the instructions its own compiler actually produced.

## Audio synthesis: proved today

Audio is where Osprey's proofs have gone furthest. [Perception](https://perceptionsynth.studio/), the music studio written in Osprey, proves its DSP maths against the Osprey code that ships, and Lean must reject a deliberately broken copy of each. Its proofs, worked examples and source live on the [Perception website](https://perceptionsynth.studio/).

{% videoPlayer "prism-daw-editing", true %}

## Where it is going: the whole compiler and runtime

The proofs cover a small part of the compiler and of the **C runtime** today. The runtime is the part of Osprey written in C that every program uses for lists, maps and text ([list_runtime.c](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/compiler/runtime/list_runtime.c), [map_runtime.c](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/compiler/runtime/map_runtime.c), [string_runtime.c](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/compiler/runtime/string_runtime.c)). The [IR to Lean plan](https://github.com/Nimblesite/osprey/blob/main/docs/plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#proofs-about-the-compilers-output-ir-lean) widens them, always in the same four steps:

1. **Read** the compiled instructions with LLVM's own tools and [@osprey/xdsl](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/xdsl/src). That package is an Osprey version of [xDSL](https://xdsl.dev/), a widely used reader for compiler code built around LLVM's [MLIR](https://mlir.llvm.org/) toolkit.
2. **Translate** each function into Lean with [ir_lean](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/proof/ir_lean/src). The functions run against a model of LLVM and of memory ([Memory.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/LlvmSubset/Memory.lean), [Exec.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/LlvmSubset/Exec.lean)).
3. **Compare** the model with the real thing on many inputs, so it is checked against what the computer really does. Every rule for a single instruction is compared with LLVM's own answer.
4. **Prove** that a run which finishes never double frees or uses freed memory ([Ledger.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/LlvmSubset/Ledger.lean)). It does not rule out a leak or a run that fails, so each function also needs a theorem saying that it finishes and what it returns.

The runtime goes through the same steps, because the C compiler turns those C files into the same kind of instructions. [Vellvm](https://github.com/vellvm/vellvm) ([Zhao, Zdancewic and colleagues](https://doi.org/10.1145/2103656.2103709)) showed earlier that LLVM's instructions can be given an exact meaning that proofs can use.

| Step | Status |
| --- | --- |
| Reading and translating | Works for the instructions the proofs need: 60 of the 94 functions of the ownership test program. |
| The general rule: a run that finishes only took steps the ownership rules allow | Checked by Lean, and replayed by Osprey's own kernel. |
| Three compiled functions (`growScalar`, `growManaged` and `growWhen` in [EmittedOwnership.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedOwnership.lean)): for every input they finish, return the right list, and only take steps the ownership rules allow | Checked by Lean, and replayed by Osprey's own kernel. |
| The runtime | Partly. Selected functions are proved, such as those that share and drop a value (at every reference count under ARC, [EmittedArcRuntime.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedArcRuntime.lean), at chosen ones under ownership, and never for threads that call at once) and some [list](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedListRules.lean), [file](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedHostRules.lean) and [process](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedProcessRules.lean) rules. The rest is not. |
| Comparing the rules with the real thing | Done for LLVM's arithmetic, comparisons, casts, addresses and floats: 265,562 cases against LLVM itself. Done for the model of the C runtime: about 610,000 calls against the runtime itself, under AddressSanitizer. |

The [IR to Lean specification](/spec/irtolean/) says what these proofs cover and what they assume.

## Mathematics too

The same checkers are now used at the frontier of mathematics. OpenAI published its solution to a Navier-Stokes problem, about the equations of how water and air flow, together with a Lean version of the proof. Mathlib, Lean's shared library of checked mathematics, states the Riemann hypothesis exactly, so a future proof of it could be checked by machine. Osprey's kernel already checks selected Lean results: see [the Mathlib port](/docs/proofs/#where-it-stands) and [the Navier-Stokes film](/docs/proofs/videos/navier-stokes-proof/).

{{ capture("/assets/images/guides/mathlib-check.png", "Recorded Mathlib tutorial: inspect a real check and its result; the Mathlib port guide distinguishes imported certificates from independent operation.", "Recorded Mathlib tutorial: Osprey's kernel checks a real Mathlib result and shows the outcome.", 1920, 1080) }}

{{ capture("/assets/images/guides/mathlib-library.png", "Recorded Mathlib tutorial: browse the library and retain the displayed assumptions and verification context.", "Osprey's Mathlib library view: each imported result keeps its assumptions and where it was checked.", 1920, 1080) }}

## The code doing it

| What | Where |
| --- | --- |
| Osprey's own proof kernel | [infer.ospml](https://github.com/Nimblesite/osprey/blob/main/src/osprey/examples/proof/kernel/src/infer.ospml), [checked.ospml](https://github.com/Nimblesite/osprey/blob/main/src/osprey/examples/proof/kernel/src/checked.ospml) |
| Ownership rules | [OwnershipLedger.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/OwnershipLedger.lean), [Ledger.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/LlvmSubset/Ledger.lean), [ir-lean.sh](https://github.com/Nimblesite/osprey/blob/main/scripts/proof/ir-lean.sh) |
| Proofs about compiled code | [EmittedOwnership.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedOwnership.lean), [EmittedArcRuntime.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedArcRuntime.lean), [every other one](https://github.com/Nimblesite/osprey/blob/main/scripts/proof/proof-guard/manifest.txt) |
| What shipped code still has to be shown to do | [owed.txt](https://github.com/Nimblesite/osprey/blob/main/scripts/proof/proof-guard/owed.txt) |
| IR to Lean | [@osprey/xdsl](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/xdsl/src), [ir_lean](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/proof/ir_lean/src), [LlvmSubset](https://github.com/Nimblesite/osprey/tree/main/src/toolchain/benchmarks/proof/tools/LlvmSubset), [ir-lean.sh](https://github.com/Nimblesite/osprey/blob/main/scripts/proof/ir-lean.sh) |
| Audio proofs | [Perception repository](https://github.com/Nimblesite/perception) |

To run the proofs about compiled code yourself, use `make _test_ir_lean_proofs`.

## Read more

- [Guarantees](/docs/guarantees/): the everyday end of this spectrum, where you state a range and the compiler holds calls in that module, and every handler, to it without a hand-written proof.
- [Theorem Proving in Lean 4](https://lean-lang.org/theorem_proving_in_lean4/) and [Functional Programming in Lean](https://lean-lang.org/functional_programming_in_lean/), the free official Lean books.
- [Software Foundations](https://softwarefoundations.cis.upenn.edu/), by Benjamin Pierce and colleagues, a free course on proving programs correct.
- [The Lean 4 Theorem Prover and Programming Language](https://doi.org/10.1007/978-3-030-79876-5_37), by Leonardo de Moura and Sebastian Ullrich.
- [Formal verification of a realistic compiler](https://xavierleroy.org/publi/compcert-CACM.pdf), by Xavier Leroy, the story of CompCert.
- [seL4: formal verification of an OS kernel](https://doi.org/10.1145/1629575.1629596), by Gerwin Klein and colleagues.
