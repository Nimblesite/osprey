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

A small translator, [ownership-lowering.mjs](https://github.com/Nimblesite/osprey/blob/main/scripts/proof/ownership-lowering.mjs), reads those instructions and writes the same steps in Lean:

```lean
def emitted : List Instr :=
  [.reserve 0, .store 0 none, .reserve 1, .store 1 none, .store 1 (some 0),
   .store 1 none, .append 0 1, .free (some 0), .store 0 (some 1), .ret 1]
```

`.append 0 1` means "make list 1 from list 0". `.free (some 0)` means "free list 0". `.ret 1` means "return list 1". The one call to the runtime becomes two steps, the append and the free. That the runtime does both is taken as given here.

Two things matter:

- **Nobody types this list.** It is generated from the compiler's real output every time. If the compiler changes, the list changes.
- **Nothing is guessed.** If the translator meets an instruction it doesn't understand, it stops with an error. It reads the instructions as text, though, and that it understands each one rightly is not proved.

### 3. Write down the rules

Next we tell Lean the rules of memory, as a tiny pretend computer called `execute` (in [OwnershipSteps.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/OwnershipSteps.lean)). It runs the steps one by one and answers `none`, meaning "broken", whenever a rule is broken:

```lean
  | .free (some reg) :: rest =>
    if (heap.lookup reg).isSome then
      execute freesNull element (heap.filter (fun entry => entry.1 != reg)) slots rest
    else none
  | [.ret reg] =>
    match heap with
    | [(owner, result)] => if owner == reg then some result else none
    | _ => none
```

The first rule: **you may only free memory that is still alive.** Freeing it twice gives `none`.

The second rule: **when the function returns, exactly one list may be left, and it must be the one being returned.** A leftover list is a leak, and it gives `none`.

### 4. State the claim and prove it

The **theorem** is the claim we want Lean to check (in [OwnershipLowering.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/OwnershipLowering.lean)):

```lean
theorem compiledGrow (xs : List α) (x : α) :
    execute (immediateDropReturn true) x [(0, xs)] [] emitted = some (xs ++ [x]) := by kernel_rfl
```

Read it like this: "For **any** list `xs` and **any** item `x`, running the compiler's code by the rules gives back `xs` with `x` on the end, and never breaks a rule." `immediateDropReturn` is read from the runtime too. It says whether freeing nothing does nothing.

The part after `by` is the **proof**. Here it is just `kernel_rfl`, which tells the kernel, the small part of Lean that checks every proof: "run the steps yourself and check that both sides come out the same." Lean does this for a list it knows nothing about, so the answer holds for every list at once. If any step leaked, freed twice or freed too early, the result would be `none`, not the right list, and Lean would refuse.

That is the whole idea:

1. Take the code the compiler really produced.
2. Write down the rules it must follow.
3. State what it should compute.
4. Let Lean check it for every input.

{{ capture("/assets/images/guides/proof-workbench-commutativity.png", "The Osprey Proof Workbench showing the theorem p ∧ q → q ∧ p, its five-step proof, the hypotheses hp : p and hq : q, and the badge Checked by the Osprey kernel.", "What a checked theorem looks like in Osprey's Proof Workbench: every step follows, so the kernel marks it Checked.", 1356, 820) }}

### 5. Prove the proof can fail

A checker that never says no is useless. So, on every run, CI breaks the compiler's code on purpose and makes sure Lean **refuses** each broken version:

| Broken on purpose | What was changed | Rule it breaks |
| --- | --- | --- |
| Leak | the free is removed | a leftover list at the return |
| Double free | the old list is freed twice | freeing memory that is not alive |
| Early free | the old list is freed before the new one is made | reading memory that was freed |
| Wrong branch | the `if` in `growWhen` picks up the wrong list | the wrong list is returned |

For example, here is the leak version. It is the same list with `.free (some 0)` missing:

```lean
  [.reserve 0, .store 0 none, .reserve 1, .store 1 none, .store 1 (some 0),
   .store 1 none, .append 0 1, .store 0 (some 1), .ret 1]
```

Two lists are now alive at the return, so running the steps does not give the claimed answer and Lean's kernel refuses the proof:

```text
error: (kernel) declaration type mismatch, 'OwnershipLowering.compiledGrow' has type
  execute (immediateDropReturn true) x [(0, xs)] [] emitted = execute (immediateDropReturn true) x [(0, xs)] [] emitted
but it is expected to have type
  execute (immediateDropReturn true) x [(0, xs)] [] emitted = some (xs ++ [x])
```

If the compiler ever produced code like this, the pull request would go red.

{% videoPlayer "proofs-that-say-no", true %}

### 6. Check the checker

Lean has been carefully built and tested, but it is still software. So each finished proof is exported and checked again by **Osprey's own proof checker**, a separate checker written in Osprey. It runs three ways: with garbage collection, with reference counting, and as WebAssembly. Each must accept the proof and report `axioms: none`, which means the proof relied on nothing unproved.

{% videoPlayer "osprey-proof-kernel", true %}

## What else is checked this way

The same steps check more of the compiler's output and runtime:

- `compiledGrowWhen`: `growWhen(xs, x, enabled)` frees the old list when it grows it, keeps it when it doesn't, and is right both ways.
- `runtimeRootOrigins`: whichever way they run, the C helpers for list append, list prepend and map set return memory they just got from the allocator, never a list or map they were given.
- `renderedStringOrigin` and `stringResultOrigins`: building a string and 15 string operations return memory they just got from the allocator, or nothing.
- `compiledPairFields` and `compiledPairQueue`: when a record with two fields is freed, each field is queued to be freed exactly once.

The compiler's borrow checker has no proof. Test programs check that it accepts the right programs and refuses the wrong ones.

## Every proof runs in CI

The required `CI` check runs every one of these proofs on each pull request that changes code. One of its test jobs runs `make _test_proof_ci`, which runs `make _test_ownership_proof`. That runs [ownership-lowering.sh](https://github.com/Nimblesite/osprey/blob/main/scripts/proof/ownership-lowering.sh), which compiles the program, translates it, checks every theorem, and checks that every broken version is refused.

You can run the same thing locally with `make _test_ownership_proof`.

## What it does not prove yet

A proof only covers what its theorem says. These theorems cover `grow`, `growWhen`, the record code and the runtime helpers above. They do **not** yet prove the compiler frees memory correctly for **every** program. That larger proof is open work in [the memory safety plan](https://github.com/Nimblesite/osprey/blob/main/docs/plans/safety/memory-safety-and-compile-time-ownership.md). Until then, every other program is checked by tests: each test program runs in ownership mode and must finish with no memory left alive. The [memory management specification](/spec/0018-memorymanagement/) lists each proof and what it assumes.

Osprey is actively evolving. Try it on your own projects and see how it fits your work.
