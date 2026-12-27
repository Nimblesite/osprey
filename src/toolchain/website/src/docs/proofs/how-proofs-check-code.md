---
layout: page
title: What is a proof, and how does it check Osprey code?
description: "A plain-English guide to proofs: what a proof is, how it differs from a test, and how a Lean theorem can describe the code Osprey's compiler produces, step by step, using memory ownership as the example."
permalink: /docs/proofs/how-proofs-check-code/
---
{% from "native-capture.njk" import capture %}

This page walks through **one example**. It is not evidence that Osprey's memory code is right: that code is tested, not proven. See [where Osprey stands today](/docs/proofs/formal-verification/#where-osprey-stands-today).

## A test checks some cases. A proof checks all of them.

Say you write a function that adds one item to a list. A **test** runs it on a few lists you pick, like `[1, 2]` and `[]`, and checks the answers. If those pass, you hope the others work too. But there are endless lists, and you only tried a few.

A **proof** is an argument that the code is right for **every** list, of every length, holding anything. A person could write that argument on paper, but people make mistakes. So we write it for a program called **Lean**, a proof checker. Lean checks every step of the argument. If a single step is wrong, Lean refuses the whole proof.

So a proof is like a test that has tried every possible input at once.

## The example: giving memory back

When an Osprey program makes a list, it borrows memory from the computer. Later it has to give that memory back. This is called **freeing** it. Three things can go wrong:

- **Leak:** the memory is never given back, so the program slowly fills up memory.
- **Double free:** the same memory is given back twice, which can crash the program or let an attacker in.
- **Use after free:** the program gives the memory back and then reads it anyway, and gets garbage.

In Osprey's `--memory=ownership` mode, the **compiler** decides where every free goes. You never write one. That is convenient, but it means you have to trust the compiler got it right. A proof would settle it. This is what one looks like.

Here is the Osprey code, from [single_owner.test.osp](https://github.com/Nimblesite/osprey/blob/main/src/osprey/tests/regressions/ownership/single_owner.test.osp):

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

- **Nobody types this.** It is generated from the compiler's output every time. The compiler's later optimizing passes can still change those instructions, so this is not the final code that ships. If the compiler changes, the Lean code changes.
- **An instruction it doesn't know is refused.** The function that holds it is left untranslated, so no theorem can be about it.

### 3. Write down the rules

Next we tell Lean how a computer runs such instructions: what each one does to numbers and to memory ([LlvmSubset](https://github.com/Nimblesite/osprey/tree/main/src/toolchain/benchmarks/proof/tools/LlvmSubset)). Every piece of memory is alive or freed, and the run stops with an error when a rule is broken. Here is the rule for freeing, shortened:

```lean
def killBlk (b : Nat) : M Unit :=
  …
      if live then … (b, .free b) :: log …
      else .error .doubleFree
```

**You may only free memory that is still alive.** Reading has the same rule, and breaking it gives `.useAfterFree`.

The append itself is C code in Osprey's runtime. The rules say what it does: it builds the longer list and frees the old one. That rule is written by hand and tested against the real runtime on [about 610,000 calls](/spec/irtolean/). It still differs from the real one: it says that memory never runs out. That is one reason why this proof doesn't count.

### 4. State the claim and prove it

The **theorem** is the claim we want Lean to check:

```lean
theorem growScalar (xs : List Val) (x : Int) :
    Answers 4 Emitted.«grow(ptr,i64)» [.ptr 0 0, .int x] (oneList xs false)
      ⟨some (.list (xs ++ [.int x]) false false), [.list (xs ++ [.int x]) false false], 1⟩ :=
  answers_by_ledger seen (holding_good _ St.empty_good) (by kernel_rfl)
```

Read it like this: "Take **any** list `xs` and **any** number `x`, with only `xs` in memory. Run the compiler's code for `grow`. It returns `xs` with `x` on the end. That list is the only thing still alive, and `1` piece of memory was freed." `Answers` also says that nothing read, wrote or freed memory after it was freed.

The part after `:=` is the **proof**. `kernel_rfl` tells the kernel, the small part of Lean that checks every proof: "run the steps yourself and check that both sides come out the same." Lean does this for a list it knows nothing about, so the answer holds for every list at once.

That is the whole idea:

1. Take the code the compiler produced.
2. Write down the rules it must follow.
3. State what it should compute.
4. Let Lean check it for every input.

{{ capture("/assets/images/guides/proof-workbench-commutativity.png", "The Osprey Proof Workbench showing the theorem p ∧ q → q ∧ p, its five-step proof, the hypotheses hp : p and hq : q, and the badge Checked by the Osprey kernel.", "What a checked theorem looks like in Osprey's Proof Workbench: every step follows, so the kernel marks it Checked.", 1356, 820) }}

### 5. Show that the proof can fail

A checker that never says no is useless. So we break the compiler's output on purpose, and Lean has to **refuse** each broken version:

| Broken on purpose | What was changed | What goes wrong |
| --- | --- | --- |
| Leak | the append no longer frees the old list | the old list is still alive at the end |
| Double free | the old list is freed again after the append | memory is freed that is not alive |
| Early free | the old list is freed before the append | memory is read after it was freed |
| Wrong branch | the `if` in `growWhen` picks up the old list | a freed list is returned |

For the leak, one call is swapped for the append that keeps the old list. The program still compiles and still returns the right list, so a test would pass. Lean refuses it, because the run now ends with two lists alive and nothing freed.

{% videoPlayer "proofs-that-say-no", true %}

### 6. Check the checker

Lean is software too, and it can have bugs. **Osprey's own proof checker**, a separate program written in Osprey, can check an exported proof again. Two checkers can still share a mistake, so this lowers the risk and doesn't remove it. Neither one can tell you that the rules in step 3 match the real computer.

{% videoPlayer "osprey-proof-kernel", true %}

## Why this example doesn't count

Osprey counts a proof only when it meets [every condition](/docs/proofs/formal-verification/#what-makes-a-proof-count). This one fails two of them: its model of the runtime differs from the real runtime, and no reviewer has signed it. Even a proof that counts would cover `grow` and nothing else. It would not show that the compiler frees memory correctly in **every** program.

Until then, [tests](/docs/memory/#how-memory-safety-is-checked) are what check Osprey's memory code.
