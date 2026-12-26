---
layout: page
title: What is a proof, and how does it check Osprey code?
description: "A plain-English guide to proofs: what a proof is, how it differs from a test, and how a Lean proof checks the exact code Osprey's compiler produced, step by step, using memory ownership as the example."
permalink: /docs/proofs/how-proofs-check-code/
---
{% from "native-capture.njk" import capture %}

## A test checks some cases. A proof checks all of them.

Say you write a function that adds one item to a list. A **test** runs it on a few lists you pick, like `[1, 2]` and `[]`, and checks the answers. If those pass, you hope the others work too. But there are endless lists, and you only tried a few.

A **proof** is an argument that the code is right for **every** list, of every length, holding anything. A person could write that argument on paper, but people make mistakes. So we write it for a program called **Lean**, a proof checker. Lean checks every step of the argument. If a single step is wrong, Lean refuses the whole proof.

So a proof is like a test that has tried every possible input at once.

## The example: giving memory back

When an Osprey program makes a list, it borrows memory from the computer. Later it has to give that memory back. This is called **freeing** it. Three things can go wrong:

- **Leak:** the memory is never given back, so the program slowly fills up memory.
- **Double free:** the same memory is given back twice, which can crash the program or let an attacker in.
- **Use after free:** the program gives the memory back and then reads it anyway, and gets garbage.

In Osprey's `--memory=ownership` mode, the **compiler** decides where every free goes. You never write one. That is convenient, but it means you have to trust the compiler got it right. The proof is how we check.

Here is the Osprey code we will check, from [single_owner.test.osp](https://github.com/Nimblesite/osprey/blob/main/src/osprey/tests/regressions/ownership/single_owner.test.osp):

```osprey
fn grow(xs, x) = listAppend(xs, x)
```

```osprey-ml
grow (xs, x) = listAppend (xs, x)
```

`grow` makes a **new** list that is the old list plus one item. The old list is no longer needed, so it must be freed **exactly once**, **after** the new list is made. Only the new list may still be alive when `grow` returns.

{% include "proof-trace.njk" %}

## How the proof checks it, step by step

### 1. Compile the real code

The compiler turns `grow` into machine-level instructions, the code that really runs. These are the important lines it produces:

```llvm
%r0 = call i8* @osprey_list_append_take(i8* %$p0, i64 %$p1, i32 0)
ret i8* %r0
```

In words: make the new list and give up the old one, then return the new list. `osprey_list_append_take` is the runtime's append for a list that nobody needs any more, so it also frees the list it is given.

### 2. Turn that code into Lean

A translator, [ir_lean](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/proof/ir_lean/src), writes the same instructions in Lean. LLVM's own importer reads them first, so nothing goes by how a line is spelled. This is what becomes of the two lines above:

```lean
    .call (some 7) (.ext .osprey_list_append_take) [0, 1, 4],
    .ret (some 7)
```

The numbers stand for values. `0` is the old list, `1` is the new item and `7` is the new list.

Two things matter:

- **Nobody types this.** It is generated from the compiler's real output every time. If the compiler changes, the Lean code changes.
- **Nothing is guessed.** If the translator meets an instruction it doesn't know, it stops with an error.

### 3. Write down the rules

Next we tell Lean how a computer runs such instructions: what each one does to numbers and to memory ([LlvmSubset](https://github.com/Nimblesite/osprey/tree/main/src/toolchain/benchmarks/proof/tools/LlvmSubset)). Every piece of memory is alive or freed, and the run stops with an error when a rule is broken. Here is the rule for freeing, shortened:

```lean
def killBlk (b : Nat) : M Unit :=
  …
      if live then … (b, .free b) :: log …
      else .error .doubleFree
```

**You may only free memory that is still alive.** Reading has the same rule, and breaking it gives `.useAfterFree`.

The append itself is C code in Osprey's runtime. The rules say what it does: it builds the longer list and frees the old one. That rule is written by hand, so CI compares it with the real runtime on [about 610,000 calls](/spec/irtolean/).

### 4. State the claim and prove it

The **theorem** is the claim we want Lean to check (in [EmittedOwnership.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedOwnership.lean)):

```lean
theorem growScalar (xs : List Val) (x : Int) :
    Answers 4 Emitted.«grow(ptr,i64)» [.ptr 0 0, .int x] (oneList xs false)
      ⟨some (.list (xs ++ [.int x]) false false), [.list (xs ++ [.int x]) false false], 1⟩ :=
  answers_by_ledger seen (holding_good _ St.empty_good) (by kernel_rfl)
```

Read it like this: "Take **any** list `xs` and **any** number `x`, with only `xs` in memory. Run the compiler's code for `grow`. It returns `xs` with `x` on the end. That list is the only thing still alive, and `1` piece of memory was freed." `Answers` also says that nothing read, wrote or freed memory after it was freed.

The part after `:=` is the **proof**. `kernel_rfl` tells the kernel, the small part of Lean that checks every proof: "run the steps yourself and check that both sides come out the same." Lean does this for a list it knows nothing about, so the answer holds for every list at once.

That is the whole idea:

1. Take the code the compiler really produced.
2. Write down the rules it must follow.
3. State what it should compute.
4. Let Lean check it for every input.

{{ capture("/assets/images/guides/proof-workbench-commutativity.png", "The Osprey Proof Workbench showing the theorem p ∧ q → q ∧ p, its five-step proof, the hypotheses hp : p and hq : q, and the badge Checked by the Osprey kernel.", "What a checked theorem looks like in Osprey's Proof Workbench: every step follows, so the kernel marks it Checked.", 1356, 820) }}

### 5. Prove the proof can fail

A checker that never says no is useless. So, on every run, CI breaks the compiler's code on purpose and makes sure Lean **refuses** each broken version:

| Broken on purpose | What was changed | What goes wrong |
| --- | --- | --- |
| Leak | the append no longer frees the old list | the old list is still alive at the end |
| Double free | the old list is freed again after the append | memory is freed that is not alive |
| Early free | the old list is freed before the append | memory is read after it was freed |
| Wrong branch | the `if` in `growWhen` picks up the old list | a freed list is returned |

For the leak, one call is swapped for the append that keeps the old list. The program still compiles and still returns the right list, so a test would pass. Lean refuses it:

```text
EmittedOwnership.lean:54:8: error: (kernel) application type mismatch
```

Line 54 is `growScalar`. The run now ends with two lists alive and nothing freed, which is not what the theorem says. If the compiler ever produced code like this, the pull request would go red.

{% videoPlayer "proofs-that-say-no", true %}

### 6. Check the checker

Lean has been carefully built and tested, but it is still software. So each finished proof is exported and checked again by **Osprey's own proof checker**, a separate checker written in Osprey. It runs three ways: with garbage collection, with reference counting, and as WebAssembly. Each must accept the proof and name the same assumptions that Lean names. For `growScalar` these are two of Lean's own basic rules, `propext` and `Quot.sound`.

{% videoPlayer "osprey-proof-kernel", true %}

## What else is checked this way

The same steps check more of what runs:

- [EmittedOwnership.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedOwnership.lean): `growWhen(xs, x, enabled)` frees the old list when it grows it and keeps it when it doesn't, for every list.
- [OwnershipRecord.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/OwnershipRecord.lean): updating one field of a record keeps the others and frees the old value of that field once.
- [EmittedOwnershipStrings.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedOwnershipStrings.lean): about forty more functions, each on inputs that were picked. Such a proof says no more than a test of those inputs, but it follows every step in memory.
- [EmittedArcRuntime.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedArcRuntime.lean): the C code that counts references frees a value exactly once, when its last owner lets go.

The compiler's borrow checker has no proof. Test programs check that it accepts the right programs and refuses the wrong ones.

## Every proof runs in CI

CI runs every one of these proofs on each pull request that changes code. You can run the ones on this page yourself with `make _test_gate_ir-lean` and `make _test_mutants_ir-lean`.

## What it does not prove yet

A proof only covers what its theorem says. These do **not** show that the compiler frees memory correctly in **every** program. Until then, every other program is checked by tests: each test program runs in ownership mode and must finish with no memory left alive.

Osprey keeps [a list of what its shipped code still owes](https://github.com/Nimblesite/osprey/blob/main/scripts/proof/proof-guard/owed.txt). Its build fails until each line has a proof, or a test that CI has seen fail with the code broken on purpose.

Osprey is actively evolving. Try it on your own projects and see how it fits your work.
