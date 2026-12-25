---
layout: page
mlTwins: manual
title: "Memory management and memory safety: garbage collection, ARC and ownership"
description: "Osprey is memory safe with no manual memory management. Choose tracing garbage collection, Perceus reference counting (ARC) or compile-time ownership with one flag, and check for memory leaks."
permalink: /docs/memory/
tags: [memory, memory-safety, garbage-collection, arc, ownership]
---

Osprey is a memory safe language. You never allocate or free memory by hand, so a program can't free a value twice, read memory after it is freed (use after free) or run past the end of a buffer. The compiler and runtime reclaim memory for you.

How they reclaim it is your choice. Pick one of three memory models with a single flag; your code stays the same:

| Memory model | Flag | How it reclaims memory | Choose it when |
| --- | --- | --- | --- |
| Tracing garbage collection | `--memory=gc` | Finds unreachable values in batches and frees them | You want the simplest start and high throughput |
| Perceus reference counting (ARC) | `--memory=arc` | Frees each value the moment its last owner is done with it | You want steady timing with no collection pauses |
| Compile-time ownership | `--memory=ownership` | Proves at compile time that each value has exactly one owner | You want the compiler to prove where every value is freed |

## One program, three memory models

```osprey
fn squares(n) = range(0, n) |> fold(List(), |acc, i| => listAppend(acc, wrapMul(i, i)))

fn main() = {
    let xs = squares(5)
    print("squares: ${toString(xs)}")
}
```

```osprey-ml
squares n = range (0, n) |> fold (List (), \(acc, i) => listAppend (acc, wrapMul (i, i)))

main () =
    xs = squares 5
    print "squares: ${toString xs}"
```

```bash
osprey squares.osp --run --memory=gc
osprey squares.osp --run --memory=arc
osprey squares.osp --run --memory=ownership
```

All three print the same line:

```text
squares: [0, 1, 4, 9, 16]
```

{% figure "/assets/images/blog/memory-backends-terminal.png", "Terminal running the same Osprey source across --memory=gc and --memory=arc with OSPREY_ARC_DEBUG=1 reporting zero live objects at exit", "Switching between --memory=gc and --memory=arc requires one build flag and zero source changes, with OSPREY_ARC_DEBUG=1 confirming zero live objects." %}

## Tracing garbage collection

The garbage collector lets values pile up, then periodically finds the ones nothing can reach and frees them together. Your program does no reference counting while it runs, which keeps ordinary code fast. The cost is that memory is freed later than it could be, and a collection briefly pauses the program.

Tracing GC is the default for native builds on macOS and Linux. It isn't available on Windows, and it stops collecting if a thread the runtime didn't start allocates Osprey values; use ARC in both cases.

## Perceus reference counting (ARC)

ARC counts the owners of each value and frees it as soon as the last one is finished with it, so memory is returned at known points and there is no collector pause. Osprey's ARC follows Perceus ([Reinking, Xie, de Moura and Leijen, PLDI 2021](https://www.microsoft.com/en-us/research/wp-content/uploads/2021/06/perceus-pldi21.pdf)): the compiler inserts each count change itself, frees a value at its last use and reuses memory that is about to be freed.

Osprey values can't be changed after they are built, so they can never form a cycle, and ARC never needs a cycle collector. ARC is the default for WebAssembly, iPhone and Android libraries and Python-hosted libraries, and the memory model to pick on Windows.

### Check a program for memory leaks

Set `OSPREY_ARC_DEBUG=1` and ARC reports what is still alive when the program exits:

```bash
OSPREY_ARC_DEBUG=1 osprey squares.osp --run --memory=arc
```

```text
squares: [0, 1, 4, 9, 16]
[osp-arc] exit: 0 live objects, 0 KiB (+1 immortal)
[osp-arc] peak_live_bytes=843
```

`0 live objects` means every value was freed. `OSPREY_ARC_DEBUG=2` also lists each value that survived, with its kind, size and count. The [profiler guide](/docs/profiling/) shows the same check in VS Code.

{% figure "/assets/images/blog/perceus-arc-benchmarks-table.png", "Osprey Benchmarks page comparing peak memory across tracing GC, Perceus ARC, compile-time ownership, and other languages", "Measured peak memory across Osprey's GC, Perceus ARC, and compile-time ownership backends on the live Benchmarks page." %}

## Compile-time ownership

With `--memory=ownership`, the compiler proves that every value has exactly one owner and frees it where that owner is last used. Nothing is counted while the program runs. You write no annotations: owners and borrows are worked out from ordinary code.

When the compiler can't prove a single owner, it stops and says why. Here, two new lists are built from `base`, and the second one reads `base` after the first has taken it:

```osprey
fn squares(n) = range(0, n) |> fold(List(), |acc, i| => listAppend(acc, wrapMul(i, i)))

fn main() = {
    let base = squares(3)
    let left = listAppend(base, 4)
    let right = listAppend(base, 5)
    print("${toString(left)} ${toString(right)}")
}
```

```osprey-ml
squares n = range (0, n) |> fold (List (), \(acc, i) => listAppend (acc, wrapMul (i, i)))

main () =
    base = squares 3
    left = listAppend (base, 4)
    right = listAppend (base, 5)
    print "${toString left} ${toString right}"
```

```text
ownership: `base` needs a second owner in `main`: a new version of the collection is derived from it while another owner keeps it; it is read again at 6:4 [MEM-OWNERSHIP-STATIC]
```

The same program runs under GC and ARC and prints `[0, 1, 4, 4] [0, 1, 4, 5]`. Ownership is the strictest model: it accepts fewer programs, and in return every free is decided before the program runs.

## What is formally verified

Osprey's proof kernel checks parts of the compiled memory code itself, not just tests of it. No memory model is fully proved. What is proved today:

- **ARC:** the runtime's retain and drop functions are proved from their compiled code at every reference count ([EmittedArcRuntime.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedArcRuntime.lean)): whatever its owners do, one call after another, a value is given up for reclaiming exactly once, when the last of them lets go. What the reclaiming itself does, and threads that call at once, are not covered. Also proved is the compiler's own ARC output for a set of test functions, some for every input and some on chosen inputs ([EmittedArcCodegen.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedArcCodegen.lean)): each run ends with every value counted once, and releasing its result leaves no memory behind.
- **Ownership:** the runtime's take, share and drop functions are proved from their compiled code at chosen reference counts ([EmittedOwnershipRuntime.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedOwnershipRuntime.lean)), along with the ownership code the compiler emits for selected functions over lists ([EmittedOwnership.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedOwnership.lean)) and over strings, records and closures ([EmittedOwnershipStrings.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedOwnershipStrings.lean)), and the cleanup that `try` and `finally` emit, on chosen inputs ([EmittedTryFinallyChecks.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedTryFinallyChecks.lean)).
- **GC:** the compiler's output for `try` and `finally` cleanup ([EmittedTryFinallyGcChecks.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedTryFinallyGcChecks.lean)) and for fiber deadline checks ([EmittedDeadlineGcChecks.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedDeadlineGcChecks.lean)) is proved under the garbage collector, on chosen inputs.

Where the compiler's output calls the C runtime, these proofs use a written model of that runtime. About 610,000 calls hold the model to the runtime itself.

Each proof is replayed by kernels built for GC, ARC and WebAssembly, and deliberately broken copies of the code must fail it. See [proofs](/docs/proofs/) for how a proof checks compiled code.

## What memory management doesn't cover

- **Files, sockets and processes** must be closed with their own functions. Dropping the Osprey value doesn't close them, under any memory model.
- **C code** called through `extern` is outside Osprey's memory safety.

The full rules are in the [memory management specification](/spec/0018-memorymanagement/).
