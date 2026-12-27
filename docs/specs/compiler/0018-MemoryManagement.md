# Memory Management

Memory reclamation is an implementation detail. Osprey source cannot select
allocation sites, release values, or observe when a value is reclaimed. Native
builds default to tracing GC (`gc`); `arc` selects Perceus reference counting. WebAssembly, Apple and Android archives, and Python-hosted libraries default to ARC.
The CLI rejects `--memory=none` and `--memory=default`. `--memory=ownership` checks that each managed allocation has one owner
([MEM-OWNERSHIP-STATIC](#compile-time-ownership-mem-ownership-static)).

## Collection Is Unobservable [MEM-OPAQUE]

Osprey has no finalizers or destructors. Source code cannot inspect addresses,
collector state, reference counts, collection order, or collection timing.

External resources such as files, sockets, processes, and foreign handles must
therefore be closed through their explicit APIs; losing the Osprey value does
not release the external resource.

## The Managed Value Heap Is Acyclic [MEM-ACYCLIC]

Managed Osprey values are immutable after construction. `mut` rebinds a name or
cell to a new value; it does not mutate an existing list, map, record, union, or
closure environment to point at a newer managed value. Consequently, the
managed heap cannot contain reference cycles and ARC does not need a cycle
collector. Raw pointers obtained through FFI are outside the managed heap.

## Ownership Lowering [MEM-OWNERSHIP]

Code generation tracks managed values in an ownership ledger:

- A fresh managed result enters its current region with one owned reference.
- Binding transfers a fresh owner or retains a borrowed value.
- Storing a managed value retains it unless a fresh owner can be moved into the
  destination.
- Region exits and proved last uses release their remaining owners.
- A returned owner transfers its reference; a returned borrow is retained.

GC and ARC share this lowering. The collector ignores general retain/release calls. ARC uses them to track live references.
Compile-time ownership adds the checks and lowering specified in
[MEM-OWNERSHIP-STATIC](#compile-time-ownership-mem-ownership-static).
Under ARC and GC, codegen lowers a proved-unique drop to the paired `osp_release_unique` hook
with LLVM allocator/free attributes, allowing `-O2` to remove a non-escaping
allocation and release. Tracing GC reclaims surviving allocations during collection. Under ownership, the compiler emits `osp_ownership_free` for a proved-unique drop. Both `osp_release_unique` and `osp_collect` return immediately in the native ownership runtime.

## Effect Continuation Threads [MEM-EFFECT-BATON]

A resumable handler runs its body on its own thread and passes one baton with its host: only the holder runs, and the others wait on a condvar. Tracing stays on across that handoff. A collection runs only while every other registered thread is parked, and scans each parked stack from its spilled registers up. Runtime blocks that hold managed pointers no stack names, such as handler stacks and operation mailboxes, are scanned as roots until they're freed. A thread outside the baton that allocates still disables collection for good, as [MEM-FIBER-ISOLATION] requires, and `OSPREY_GC_DEBUG=1` reports when that happens.

A body thread has 256 MiB of address space for its stack, committed as it's touched, so deep recursion inside a handler behaves like deep recursion outside one.

When a control arm ends in `resume` and retiring its mailbox preserves the current logical turn, the dispatcher retires the arm frame and mailbox before resuming the body. Each completed round then releases its GC roots before the next dispatch. An arm whose mailbox still holds the turn resumes inline to preserve deep resumption ownership ([SERIAL-TURN]).

## Collecting While Fibers Run [MEM-GC-SAFEPOINT]

Fibers run at the same time, so tracing needs them all stopped. A thread that wants a collection asks, and the others stop at their next allocation or wherever they block in the runtime: `await`, a channel, `select` or `sleep`. Whichever arrives last collects, and each parked stack is scanned from its spilled registers up. A fiber's capture cell and result, and a channel's buffered values, are scanned blocks.

Asking never blocks for long, because a thread can be in a loop that never allocates, or in a system call waiting on the thread that asked. After 10 ms the collection is put off until more has been allocated, each time further away, up to 256 MiB, so a thread that won't stop costs memory, not progress.

Any other thread that allocates, such as a server's connection thread, still turns collection off for the rest of the process. Such a thread is not registered, so nothing can know its stack is still. On platforms with no exact query for a thread's stack bounds, fiber threads count as such a thread.

## Fiber Boundary Ownership [MEM-FIBER-ISOLATION]

`spawn` allocates a capture cell for that spawn and transfers one reference to
the runtime. The fiber releases the cell after its thunk returns. A managed
result is retained as a runtime root after the thunk returns. Every `await`
retains a separate reference for that receiving side, so repeated awaits are
safe. Once all spawned computations are quiescent, normal program teardown
releases runtime roots after language-owned values have dropped; teardown does
not invalidate cached results while another fiber can still await them. A
managed value boxed into a channel is likewise retained for the receiving side.

The runtime may therefore co-own managed allocations across fiber threads.
Before creating the first pthread-backed fiber it calls
`osp_mem_notify_multithreaded`: ARC switches from its single-threaded fast path
to synchronized retain/release operations, while the conservative GC takes its heap lock on every allocation and
collection from then on. A fiber or effect thread registers with the collector
and keeps collection on; the first allocation from a thread that never
registered turns collection off for the rest of the run ([MEM-EFFECT-BATON]). Deterministic fiber mode
runs the same ownership protocol without creating a thread.

Under compile-time ownership
([MEM-OWNERSHIP-STATIC](#compile-time-ownership-mem-ownership-static)) this
runtime co-ownership is replaced: ownership transfers to exactly one side and
a second `await` of a managed result is refused
([MEM-OWNERSHIP-STATIC-FIBERS]). The checking mode doesn't enforce the
`await` rule yet.

## Values on Several Cores [MEM-MULTICORE]

**Status: decided, not built.** Today every heap operation takes one lock once a second thread exists. This is the design that replaces it. The user-visible rule is [CONCURRENCY-MULTICORE](../language/0011-LightweightFibersAndConcurrency.md#fibers-on-several-cores-concurrency-multicore).

- **A value starts local.** Only the fiber that made it can reach it, so its count is a plain number and changing it takes no lock and no atomic instruction.
- **Crossing marks it shared.** `spawn`, `send`, a fiber's result, handler state and a value given to a runtime thread are the only ways across. Before the value crosses, it and everything it reaches is marked shared in its header. A shared count is changed with atomic instructions [Reinking 2021; Ullrich 2019].
- **One invariant.** A shared block never points at a local one. Immutable values keep it by themselves: nothing can store a local value into a shared one afterwards.
- **Reuse fits it.** A shared block whose atomic count is one has a single holder again. [In-place reuse](#in-place-reuse-mem-reuse) may take it, and it becomes local as it is rewritten, whatever its fields are. So a value handed over to another fiber is reused there with no copy, and one that both sides hold is copied.
- **Allocation is local too.** Each thread has its own pool. A block freed by another thread goes back to its owner's pool through a list that takes no lock.
- **Backends.** `ownership` has one owner and no count, so it needs only the allocator. `gc` gives each thread its own pages and still stops every fiber to collect ([MEM-GC-SAFEPOINT]).
- **One definition.** What each operation does to a count and its shared mark is written once in Lean, and the runtime's C is generated from it, as for [MEM-REUSE-RULE](#one-definition-of-the-rule-mem-reuse-rule). The atomic operations themselves stay hand written, because the generator has no atomic instructions. Tests cover them, and they add nothing to the formal verification score.

## Backend Selection [MEM-BACKENDS]

### Why GC is the native default

GC makes ordinary `osp_retain` and `osp_release` calls no-ops, reclaiming unreachable values during collection instead. ARC updates reference counts at ownership changes and releases an allocation when its last owner is dropped. Osprey defaults to GC to avoid that per-ownership-change bookkeeping as the starting policy for native programs; allocation tracking and collection still cost time and memory. This is a policy choice, not a claim that GC is faster than ARC on every workload.

The tradeoff is delayed reclamation, conservative retention and collection pauses. Choose `--memory=arc` when prompt reclamation or avoiding tracing pauses matters, then measure the application. Both backends are automatic and require no ownership annotations. Files, sockets and other external resources still need explicit cleanup under either backend.

The current GC is supported on Apple and glibc-Linux, not Windows. It stops collecting once a thread that never registered with it allocates ([MEM-EFFECT-BATON]). Use ARC on Windows and for native programs whose own threads allocate. WebAssembly, mobile and Python-library targets default to ARC and reject explicit tracing GC. Their managed runtime selection never falls back to unmanaged allocation. Exported host-library globals remain alive for later calls; `--entry-only` programs release globals on return, and native, WASM and mobile differential suites require zero live ARC allocations.

Heap allocation sites use the same IR symbols across backends. For these
backends, native selection changes the runtime archive passed to the linker:

- `ownership` uses `src/toolchain/compiler/runtime/memory_ownership.c`.
- `gc` uses `src/toolchain/compiler/runtime/memory_gc.c`.
- `arc` uses `src/toolchain/compiler/runtime/memory_arc.c`.

The C runtime memory tests exercise each backend directly. The differential
conformance targets exercise compiled Osprey programs and compare their output;
the ARC target additionally checks its live-allocation counter at process exit.
`OSPREY_ARC_DEBUG=1` arms that counter and prints the count of blocks still
live when the program exits; `OSPREY_ARC_DEBUG=2` also lists each survivor with
its kind, size and reference count. Unset, ARC keeps no counters.

### Tracing Heap Layout [MEM-BACKENDS-GC-HEAP]

The tracing backend keeps a block in one of two places, chosen by its size.

**Small blocks, up to 1024 bytes, are cells of size-class pages.** A page is a 64 KiB region, aligned to 64 KiB, that holds cells of one size. Cell sizes step by 16 bytes, so there are 64 classes, and every cell is 16-byte aligned.

- **Allocation** takes a cell from a page of the block's class that has room: first a cell a collection found dead, lowest address first, then a cell never used. It makes no system allocator call and no table insert. A new page is taken from the system only when no page of the class has room.
- **Lookup** of a scanned word masks the address to its page, then divides the offset by the cell size. The word names a block only when it is the first byte of a cell in use. A byte inside a cell, a dead cell, a cell never used and the page's own header name nothing, which is the rule the table applies, so no program retains more or less than it did with the table alone.
- **Per-block state** (size, marked, finalizer, string, pinned, leaf) is an 8-byte record per cell in an array at the head of the page, outside the cells. A dead cell's record links the page's dead cells, so a dead cell's own bytes are never written.
- **Sweep** unmarks a page's survivors and lists every other cell as dead. A page left with no live cell goes back to the system. Finalizers of every dying block, in pages and in the table, run before any block of that collection is freed or reused.

**Larger blocks keep the system allocator and one open-addressing table** keyed by the block's address. A collection frees the unmarked ones and reseats the survivors in place. The table keeps its capacity between collections and shrinks only after a collection that peaked below it.

A small block also becomes a table block when no page can be had (the system refused one), and always in a symbolic build (`OSP_SYMBOLIC`), where the engine must see each block as an object of its own. `OSPREY_GC_PAGES=0` turns the pages off for a run, so every block is a table block: it exists to compare the two layouts and for the runtime's out-of-memory tests, which refuse one system block by its size.

Measured on `binarytrees` (Apple M4 Max, same binary, `OSPREY_GC_PAGES=0` against the default): 1.37 s with the table alone, 0.25 s with pages. Before pages the program's own code was about 5% of that run: `malloc` and `free` took about 38%, the table insert on each allocation about 28%, and collection about 25%. `exprtree`, `mergesort`, `quicksort` and `wordfreq` are also faster and no benchmark case is slower. Peak resident memory moves with how full the pages are: `exprtree` falls from 22.7 MB to 11.7 MB, while `mergesort`, `quicksort` and `wordfreq` rise by about 5 MB, because a page with one live cell stays.

The collection budget's floor stays at 4 MiB (`OSPREY_GC_HEAP_MB`). With pages, 2 MiB halves `binarytrees`' peak memory (17.5 MB to 9.8 MB) but slows it from 0.25 s to 0.33 s, and 1 MiB slows it to 0.52 s.

An earlier recycling pool that sat on top of the system allocator made `binarytrees` about 12 times slower, because it cycled a cold working set. Pages replace the allocator for small blocks instead of adding a layer to it.

The collection rules do not change: [MEM-OPAQUE], [MEM-GC-SAFEPOINT] and [MEM-EFFECT-BATON] hold as written, and the supported platforms stay the same.

### Container Element Ownership [MEM-BACKENDS-ELEMENTS]

Persistent container slots use an erased `int64` ABI, so the runtime cannot
infer whether a slot is a managed pointer from its bits. Lists carry an
`elem_managed` flag. Maps derive key ownership from the key type and carry a
separate managed-value flag. Codegen supplies these flags from static types.

- Insertion gives the container an owned key/value reference.
- Path copying and builders retain every managed key, value, or child they
  continue to share.
- Lookup, iteration, loop elements, and list-pattern heads borrow from the
  container; they do not create an owned reference by themselves.

### Backend Hook ABI [MEM-BACKENDS-CUSTOM]

The runtime archives implement the same internal C hooks: allocation,
tagged allocation, retain, release, proved-unique release, layout stamping,
finalizer registration, multithread notification, and collection. Backends
that do not use a hook implement it as a no-op. This ABI keeps emitted IR
independent of the selected native backend.

### Shared code and research basis [MEM-BACKENDS-SHARED]

The three backends share code wherever one implementation is right for all of them, and each follows the published technique for its kind in full. Sharing never weakens a technique: where the best algorithm for one backend differs, that backend has its own code, as each has its own allocator and reclamation today. Nothing requires the backends to be decoupled, and a copy of shared logic in two backends is a defect.

| Shared by | Code | Why one implementation is right |
| --- | --- | --- |
| all three | the hook ABI (`memory_hooks.h`), block layouts, the heap ceiling (`memory_heap_limit.h`) | The emitted IR and the limit a program may reach don't depend on how memory is reclaimed. |
| `arc` and `ownership` | the tracked heap (`memory_tracked_heap.h`): headers, the live-block registry, the non-recursive walk that frees a block's children | Both free a block at a point the compiler chose. ARC adds a count; ownership adds none. |
| `arc` and `ownership` | the ownership ledger in `osprey-codegen` (`arc/**`) | Both run the Perceus last-use analysis [Reinking 2021]. ARC emits `dup` where a second owner is needed; ownership refuses the program there. |
| all three | the list and map runtime | One persistent structure; each backend supplies allocation, release and the element ownership rule ([MEM-BACKENDS-ELEMENTS]). |

Each backend follows the research for its kind:

- **`gc`** is a conservative, non-moving mark-and-sweep collector in the line of McCarthy, "Recursive Functions of Symbolic Expressions and Their Computation by Machine, Part I" (Communications of the ACM 3(4), 1960, [doi:10.1145/367177.367199](https://doi.org/10.1145/367177.367199)) and Boehm and Weiser, "Garbage Collection in an Uncooperative Environment" (Software: Practice and Experience 18(9), 1988, [doi:10.1002/spe.4380180902](https://doi.org/10.1002/spe.4380180902)). Its guard against false retention, treating a word as a root only when it equals an allocation base, addresses the problem studied in Boehm, "Space Efficient Conservative Garbage Collection" (PLDI 1993, [doi:10.1145/173262.155109](https://doi.org/10.1145/173262.155109)).
- **`arc`** is reference counting, first described in Collins, "A Method for Overlapping and Erasure of Lists" (Communications of the ACM 3(12), 1960, [doi:10.1145/367487.367501](https://doi.org/10.1145/367487.367501)), made precise by Perceus ([GC-ARC-PERCEUS]).
- **`ownership`** follows [MEM-OWNERSHIP-STATIC-BASIS](#research-synthesis-mem-ownership-static-basis).

Tracing and counting are two views of one problem, and a design may combine them: Bacon, Cheng and Rajan, "A Unified Theory of Garbage Collection" (OOPSLA 2004, [doi:10.1145/1028976.1028982](https://doi.org/10.1145/1028976.1028982)). That is the ground for sharing code between the backends.

### Heap Ceiling [MEM-HEAP-CEILING]

The managed heap of a native program has a ceiling under both reclaiming backends. It is `OSPREY_HEAP_MAX_MB` mebibytes when that variable holds a positive number, and half of the machine's physical memory otherwise. Where the host does not report its physical memory (Windows and WebAssembly today) there is no ceiling unless the variable sets one.

The ceiling counts what the heap holds, not what the program has allocated in total:

- **GC** counts the bytes of every tracked block. Before a request would pass the ceiling the collector runs, so garbage is reclaimed first. While other threads are slow to park it asks again, for about a second in total.
- **ARC** counts the bytes it holds from the system allocator, which includes dead blocks parked for reuse. Before a request would pass the ceiling every parked block is returned to the system.

A refused request follows a typed failure path ([FAILURE-EXPLICIT]). The runtime currently exits with status 71 for a full heap when the allocation site has no failure branch. Replacing that exit is open in the [runtime hardening plan](../../plans/safety/memory-safety-and-compile-time-ownership.md#runtime-hardening). The symbolic engine sets its own memory bound.

### Refused Blocks and Exhausted Stacks [MEM-REFUSED-STOP]

Allocation refusal in builtins and stack exhaustion also require typed failure paths. The runtime still diagnoses both and exits with status 71. The hardening plan tracks the missing branches.

### Conservative Tracing GC [GC-TRACE-CONSERVATIVE]

The native GC records managed allocation base addresses and conservatively
scans the native stack, flushed registers, and data/BSS ranges. A word is a root
only when it equals a registered allocation base. A false positive can retain an
otherwise dead object but cannot make the collector free a reachable one. The
collector is non-moving.

Apple and glibc-Linux targets provide stack and executable data/BSS bounds.
Windows reads the stack's high bound from the TEB, covered by the caller-stack
root regression in the Windows workflow. Windows executable data/BSS ranges
are still not scanned, so the GC backend is **not part of the supported
Windows contract** until global-root discovery and its required Windows
regression are implemented. Windows native callers should select `--memory=arc` explicitly.

Any registered thread may collect once every other registered thread is parked
([MEM-GC-SAFEPOINT]). The first allocation from a thread that never registered
permanently disables collection, while heap access remains synchronized.

The trace keeps its pending blocks on a stack that grows on demand. When that
stack cannot get memory, the block that found no room is already marked, and the
collector scans every marked block again until a pass drops nothing. Running out
of memory during a collection therefore slows it and never frees a reachable
block (`mark_stack_refused_child` in `memory_gc_page_tests.c`).

#### Leaf blocks are marked, never scanned [GC-TRACE-LEAF]

A block whose body holds no managed pointer is a leaf: it is marked when a scan
reaches it, but its own words are never scanned. Strings are leaves, and so is
any block whose layout is set to `OSP_MEM_RAW` through `osp_mem_set_layout`,
which is how the list runtime declares a scalar-element leaf (the element kind
comes from the codegen's one `is_managed_ptr` predicate, the same flag ARC
depends on). A word in a leaf that happens to equal a block's address therefore
retains nothing. Without this, a heap of float sample buffers cost one table
lookup per word on every collection: the DAW's song renderer spent about 60% of
its time in `gc_scan_range`, which this rule cuts to under 5%. A block
allocated through plain `osp_alloc` keeps being scanned, because its contents
are not declared.

### Perceus ARC [GC-ARC-PERCEUS]

Reinking, Xie, de Moura and Leijen derive precise `dup`/`drop` insertion and reuse from a linear resource calculus. Osprey's ARC implementation follows the insertion algorithm in the extended technical report. The reuse half is specified in [MEM-REUSE](#in-place-reuse-mem-reuse) and is mostly missing. [Perceus (PLDI 2021)](https://www.microsoft.com/en-us/research/wp-content/uploads/2021/06/perceus-pldi21.pdf) · [MSR-TR-2020-42](https://www.microsoft.com/en-us/research/wp-content/uploads/2020/11/perceus-tr-v1.pdf)

The ARC backend stores a 16-byte header before each managed body: a layout word,
a signed reference count, and the body size. Retain/release first probe the live
allocation registry, so literals, foreign pointers, and other unmanaged
pointers are safe no-ops.

The layout word identifies raw blocks, pointer masks, list headers, pointer
arrays, and finalized list headers: a header whose body owns a resource beyond
the heap (a GPU buffer's copy on the device, [GPU-BUFFER-RESIDENT](../runtime/0034-GPUComputation.md#device-resident-buffers--gpu-buffer-resident),
a fiber, [CONCURRENCY-FIBER-LIFETIME](../language/0011-LightweightFibersAndConcurrency.md#fiber-lifetime-concurrency-fiber-lifetime),
or a channel, [CONCURRENCY-CHANNEL-LIFETIME](../language/0011-LightweightFibersAndConcurrency.md#channel-lifetime-concurrency-channel-lifetime))
passes through the finalizer its owning runtime unit registers before its data
is released; the tracing collector runs the same finalizer at the sweep that
reclaims the header, and ownership at the explicit free.

**Finalizers [MEM-BACKENDS-FINALIZERS].** Bits 8 to 15 of an external header's
layout word name its subtype: 0 a plain header, 1 a GPU buffer, 2 a fiber
handle, 3 a channel handle. `osp_mem_set_finalizer(meta, finalize)` registers one finalizer per
subtype, so one unit never replaces another's. The tracing collector keeps the
subtype in the block's mark word. Ownership drops a GPU buffer by its layout,
whatever is registered, and runs no finalizer for a plain header. A finalizer may run with the heap lock held
or the world stopped, so it MUST NOT allocate, release a managed value, or take
a lock the heap can wait on; it hands its work to its unit, which does it
outside the collector ([Boehm, POPL 2003](https://www.hboehm.info/popl03/web)). An explicit free of a GPU-tagged header releases its device resource or file mapping before dropping the data. An ordinary external header drops only its data. Releases walk
managed child slots non-recursively. Persistent list and
map nodes retain shared structure and release the portion no longer referenced
by any live version. ARC operations start lock-free and become mutex-protected
before a pthread-backed fiber is spawned.

**Arguments of an inlined body.** A generic function and its lambda arguments
are lowered into their caller, so a parameter there is another name for the
caller's value. When a path through the body reads that parameter more than
once, or runs a lambda that captured it more than once, no single read may take
the value: a function that takes ownership receives a counted reference and the
caller's statement keeps its own ([#866](https://github.com/Nimblesite/osprey/issues/866)).

### In-Place Reuse [MEM-REUSE]

**Status: overdue. Built for some list and map loops only.** A functional program replaces values instead of changing them. When the old value has no other owner, its memory becomes the new value's memory: nothing is allocated, nothing is freed and the fields that stay the same are not touched. This is the second half of the Perceus design, and a reference count without it pays for counting and gets half the benefit.

```osprey
type Tree = Leaf | Node { left: Tree, value: int, right: Tree }

fn inc(t) = match t {
  Leaf => Leaf
  Node { left, value, right } => Node { left: inc(left), value: wrapAdd(value, 1), right: inc(right) }
}
```

When nothing else holds `t`, `inc(t)` MUST walk the tree and write each new `value` into the node it came from. A tree of 100 nodes takes no new block. Today it takes 100.

#### When a block is reused [MEM-REUSE-WHEN]

A block is reused when all of these hold. The rule names no type, field, builtin or loop form, so two programs that differ only in one of those are treated alike.

1. The program is done with the old value: a `match` took it apart, a record update replaced it, or its last read has passed.
2. Its count is one. The compiler leaves the test out where it already knows the answer, and tests the count at run time where it does not. A shared value, a literal, a foreign pointer and a block with a finalizer are never reused.
3. The new value needs a block of the same size class. Its type and constructor may differ.

When the test fails the program copies, as it does today. The output is the same either way ([MEM-OPAQUE]).

A function that rebuilds a parameter takes ownership of it ([MEM-OWNERSHIP-STATIC-PARAMETERS](#owned-parameters-mem-ownership-static-parameters)), because a borrowed value always has another owner. A caller that reads its argument again keeps a counted reference, so that call copies.

#### What must be reused [MEM-REUSE-SHAPES]

New blocks for each step, when the old value has one owner. "Today" is v0.51.2 under `--memory=arc`, counted by running each program with 100 and 300 steps and dividing the difference.

| Shape | Today | Required |
| --- | ---: | ---: |
| `[MEM-REUSE-RECORD]` A record update or a rebuilt record, in a function, a `match`, a loop or a fold, whatever its fields are | 1 | 0 |
| `[MEM-REUSE-VARIANT]` A union value matched and rebuilt, as the same variant or another of the same size | 1 | 0 |
| `[MEM-REUSE-RECURSIVE]` A recursive union mapped to a new one, for each node | 1 | 0 |
| `[MEM-REUSE-NESTED]` A record inside a record, both updated | 2 | 0 |
| `[MEM-REUSE-FIELD]` A list or map held in a record and extended there | 3 | 0, plus list growth |
| `[MEM-REUSE-RESULT]` A `Result` unwrapped and built again on the next step, holding a record that is updated | 2 | 0 |
| `[MEM-REUSE-LIST]` `mapList`, `filterList`, `listReverse` or `listSort` on a list of 1,000 numbers | 34 to 36 | 0 |
| `[MEM-REUSE-MAP]` `mapSet` of a new key, then `mapRemove` of it | 5 | the new key's own nodes |
| `[BUILTIN-LIST-APPEND]` `listAppend` to an accumulator | 0, plus list growth | the same |
| `mapSet` of a key the map has | 0 | 0 |

The `[MEM-REUSE-FIELD]` row shows why the rule may not name a shape. A fold whose record holds a number and a list reuses everything today. Give that record a `string` field it never touches, or compute the appended number with a function call, and the same loop takes three new blocks a step.

#### Limits on reuse [MEM-REUSE-SAFETY]

- **No live reader.** A block is reused only after the last read of the old value and of every borrow of it. A snapshot taken earlier keeps its contents ([#804](https://github.com/Nimblesite/osprey/issues/804) was a list accumulator that broke this).
- **No held memory.** A block waiting to be reused is dead memory the program still holds. It is not kept across a call that can allocate or run for long, so reuse never raises peak memory beyond a constant for each live call [Lorenzen 2022].
- **Every way out.** An abort, a fault, an early exit or a dropped continuation between the old value and the new one releases the waiting block, once.
- **Fibers.** A value another fiber holds has a second owner, so it is copied. A value handed over whole has one owner, on the other side, and is reused there. The count is read under the heap lock today and by the rules of [MEM-MULTICORE](#values-on-several-cores-mem-multicore) once those replace it.
- **Backends.** `arc` tests the count. `ownership` never tests: an accepted program has one owner, so every shape it accepts in the table is reused. `gc` keeps no counts and reuses only where the compiler knows without asking, as list accumulators do now.

#### One definition of the rule [MEM-REUSE-RULE]

Reuse is correct by construction. Whether a block may be reused is a small question about a count, a layout word and two sizes, so it is to be written once, in Lean, with its safety laws beside it. The C the runtime runs and the Rust the compiler runs are generated from that definition, and a build whose copy differs from the generator's output fails. Nobody writes the rule a second time by hand.

What can't be generated yet, such as the code that moves fields and the pass that pairs an old value with a new one, stays hand written, because the generator prints only decisions over numbers and not code that writes memory. Tests run it for every shape and fail when an instruction is changed. It adds nothing to the formal verification score, and neither does a separate Lean description of it.

#### How reuse is checked [MEM-REUSE-CHECK]

The runtime counts the blocks a program asks for, under the same switch as the live-block count. CI compiles real programs, runs them and compares that count with the table: a figure above it fails, and the recorded figures only go down. Output, timing and leak checks cannot see a missing reuse, so none of them stands in for this one. Each row runs in every variant that must not matter: other field types and more fields, the step inlined and as a named function, an annotated and a generic one, and each flavor that can spell it. Each row also runs with a second owner, where the program must copy and the old value must read back unchanged.

## Compile-Time Ownership [MEM-OWNERSHIP-STATIC]

`--memory=ownership` accepts a program only when the compiler can prove one
owner per managed allocation and keep that allocation alive through all of
its borrows. The ownership ledger ([MEM-OWNERSHIP]) infers owners and borrows
from ordinary Osprey source. Delivery is
tracked by [the memory safety plan](../../plans/safety/memory-safety-and-compile-time-ownership.md).

**What is built.** The ledger runs in a checking mode. Wherever it would count
a reference at run time, because it cannot move the one reference that exists,
it reports the value instead, and a program with any report isn't compiled.
An accepted program therefore counts no reference to a source value: each one
is released by the owner that holds it at its last use. Accepted programs
link `memory_ownership.c`. Generated helpers and runtime collection internals
still have sharing cases tracked by the memory safety plan. The compiler enforces the
source-level sharing rule below:
an operation that derives a new version of a list or map (`listAppend`,
`listPrepend`, `listReverse`, `listSort`, `+`, `mapSet`, `mapRemove`,
`mapMerge`) takes its source by move and releases it as soon as the new
version exists, and a `...rest` pattern binding is a view lent by the matched
list, which takes nothing from its nodes and may not be stored, returned or
used to derive a version. A `fold` step owns the accumulator it is given.

**What is refused.** A value needs a second owner, and the program is
refused, when:

- a value read out of a temporary that only lends it, a `mut` binding or a
  file-scope binding is given a name (anything else borrows or moves, see
  [MEM-OWNERSHIP-STATIC-BORROWS](#inferred-borrows-mem-ownership-static-borrows));
- it is stored in a list, Result, anonymous record, cell or a fiber's closure
  while its owner keeps it (a named record or union constructor and a closure
  literal lend instead, see
  [MEM-OWNERSHIP-STATIC-BORROWS](#inferred-borrows-mem-ownership-static-borrows));
- a value that holds a lent field is returned, stored, bound at file scope or
  yielded by one arm of a `match` where another arm yields a new value;
- a function returns a borrowed parameter, a field that remains owned by
  that parameter's owner, or a file-scope binding;
- one arm of a `match` yields a value something else still owns where another
  arm yields a new value;
- it is given to a function that takes ownership of that parameter while the
  caller reads it again;
- it is handed to a fiber, channel, handler or collection that keeps it;
- a new version of a list or map is derived from it while another owner
  keeps it, or from a `...rest` view;
- a `mut` file-scope binding holds it as well as its owner (a binding that is
  never reassigned hands the module its one reference instead).

The diagnostic gives the statement, the function, the binding that names the
value when one does, which of these applies, and the other use that keeps the
value from moving: a later read with its place, or a second read in the same
statement.

```text
main.osp: 12:4: ownership: `made` needs a second owner in `main`: it is given to a function that takes ownership of it; it is read again at 13:4 [MEM-OWNERSHIP-STATIC]
```

A fresh value passed straight to its use is moved and never refused. A binding
read exactly once by a statement, on a path that runs once, and never read
after it gives its value to the record, list, closure or binding that takes
it there. The caller keeps borrowed arguments alive for the call and owns
the function result. Managed values can have several read-only aliases,
subject to the owner's lifetime. Collection stays unobservable
([MEM-OPAQUE]). A program accepted by multiple backends produces identical
output under each.

### Safety obligations [MEM-OWNERSHIP-STATIC-SAFETY]

- **Lifetime.** A borrow may be used only while its owner keeps the same
  allocation alive. Moving or replacing the owner, or reusing its storage,
  must preserve every live borrow. The checker must account for aliases of
  aggregate fields, borrowed call arguments and closure captures. Marshall
  and Orchard formalize the distinction between uniqueness and temporary
  shared access for functional languages. [Functional Ownership through Fractional Uniqueness (OOPSLA 2024)](https://kar.kent.ac.uk/105880/1/D.%20Orchard%20-%20Functional%20ownership%20through%20fractional%20uniqueness%20-%20PPDF.pdf)
- **Transfer and drop.** On each execution path an owned value is moved or
  freed exactly once by its current owner. At a control-flow join the
  compiler must account for the owners and borrows on each incoming edge.
  Reuse requires proof that no live alias would observe the old storage.
  The backend lowers those obligations to direct frees and moves. Built: the
  code of an accepted module contains no `osp_retain` or `osp_release` call.
  The compiler checks this on every module it accepts and reports a fault
  instead of building one that counts, because the model has no action that
  counts ([MEM-OWNERSHIP-STATIC-MODEL]). Perceus supplies the
  last-use resource accounting that motivates these rules. [Perceus (PLDI 2021)](https://www.microsoft.com/en-us/research/wp-content/uploads/2021/06/perceus-pldi21.pdf)
- **Calls.** Every call must agree with the callee on which arguments move
  and which are lent. Indirect calls, partial applications and any call that
  borrows and consumes aliases to the same allocation need that proof too.
  Reject a transfer when the compiler cannot prove it. Ullrich and de Moura
  describe inferred parameter modes and explain the aliasing hazards at
  calls in an eager functional compiler. [Counting Immutable Beans, §5 (IFL 2019)](https://pp.ipd.kit.edu/uploads/publikationen/ullrich19counting.pdf)
- **Runtime boundary.** An allocating runtime or foreign helper must obey
  the ownership and lifetime contract of its interface. Foreign hosts must
  follow the documented transfer and release rules. RustBelt demonstrates
  how unsafe implementations carry a proof obligation at each safe
  interface, which is the model for these review boundaries. [RustBelt (POPL 2018)](https://people.mpi-sws.org/~dreyer/papers/rustbelt/paper.pdf)

These papers motivate Osprey's proof obligations. Verification of Osprey's
lowering and runtime is tracked in the memory safety plan.

### Verification [MEM-OWNERSHIP-STATIC-VERIFICATION]

On native and WASI targets, `--check --memory=ownership` applies the same ownership rules as LLVM emission and reports the same ownership diagnostics. Check-only compilation ends before linking or execution.

Check ownership and live borrows in the lowered program at transfers, frees,
storage reuse, call boundaries and every continuation exit. At each move,
the analysis must account for aliases of the allocation, including aliases
reachable through fields or captures. An unproved path is rejected before
emission. Exit-time counts cannot detect an earlier use-after-free or
double free. Exercise accepted paths with freed-memory checking and compare
their output with GC and ARC. Rejection tests must cover escaping borrows,
calls that alias an owner with a live borrow, and continuations that would
duplicate an owner. Acceptance tests must cover cleanup when a continuation
is discarded, as well as ordinary returns and successful resumption.

#### The ledger model [MEM-OWNERSHIP-STATIC-MODEL]

The rules of this backend are theorems about one transition system, stated in Lean and replayed by Osprey's proof kernel. [Model and proofs](../../../src/toolchain/benchmarks/proof/tools/OwnershipLedger.lean), [proof gate](../../../scripts/proof/ownership-ledger.sh).

**State.** Let S be the set of slots: a binding, a temporary, a record or union field, a closure capture, a caller. An allocation is a cell c = (live, O, L) with live ∈ 𝔹, owners O ∈ S\*, and loans L ⊆ S × S, where (b, o) ∈ L reads "slot b borrows from owner o". The freed cell is ⊥ = (false, [], ∅) and own(o) = (true, [o], ∅). A heap is a map h : ℕ → Cell.

**Invariant.** Valid(c) ⟺ (live ∧ ∃ o. O = [o] ∧ ∀ (b, o′) ∈ L. o′ = o) ∨ (¬live ∧ O = [] ∧ L = ∅). Safe(h) ⟺ ∀ a. Valid(h(a)). A live allocation has exactly one owner and every loan names it; a freed one has no owner and no loan.

**Transitions.** step : Cell × Action ⇀ Cell is partial. Where the guard fails the compiler refuses the program.

| Action | Guard | Result | Lowering |
| --- | --- | --- | --- |
| alloc(o) | c = ⊥ | own(o) | A constructor, literal or call result registers its owner. |
| borrow(b, o) | live ∧ O = [o] ∧ b ≠ o ∧ ∀ (b′, \_) ∈ L. b′ ≠ b | (live, O, L ∪ {(b, o)}) | A `let` alias, a lent field, a lent capture ([MEM-OWNERSHIP-STATIC-BORROWS]). |
| read(s) | live ∧ (s ∈ O ∨ ∃ o. (s, o) ∈ L) | c | Any use of a value. |
| endBorrow(b) | none | (live, O, L ∖ {(b, o) : o ∈ S}) | The borrower's last read; the death of a holder. |
| move(s, d) | c = own(s) | own(d) | A last-use move, a return, a field taken out of a temporary ([MEM-OWNERSHIP-STATIC-PATHS]). |
| free(o) | c = own(o) | ⊥ | A last-use release or a region exit. |

A path h ⟶\* h′ applies accepted steps to single cells of a heap, in any order, along either incoming edge of a join.

**Theorems.** All 27 are checked by Lean 4.25 and replayed by the GC, ARC and WASI builds of Osprey's proof kernel, which must each answer `PASS` with the listed axioms and no others.

| Theorem | Statement | Rule it discharges | Axioms |
| --- | --- | --- | --- |
| `step_preserves` | Valid(c) ∧ step(c, a) = c′ ⟹ Valid(c′) | Every accepted action keeps one owner and live lenders. | propext, Quot.sound |
| `from_empty` | (λ\_. ⊥) ⟶\* h ⟹ Safe(h) | Every heap an accepted program reaches is safe. | propext, Quot.sound |
| `dead_rejects` | step(⊥, a) = c′ ⟹ a ∈ {alloc(o), endBorrow(b)} | No read, borrow, move or free after a free: no use after free, no double free. | propext, Quot.sound |
| `lent_pins_owner` | step(c, borrow(f, o)) = c′ ⟹ ∀ d. step(c′, free(o)) = ∅ ∧ step(c′, move(o, d)) = ∅ | A lent field or capture pins its lender, so a lending value can't be returned, stored or sent past its lender's region. | propext |
| `lent_field_not_freed` | step(c, borrow(f, o)) = c′ ⟹ step(c′, free(f)) = ∅ | A holder frees nothing through a lent field: the field is left out of its drop walk. | propext |
| `lent_then_released` | f ≠ o ⟹ ⊥ ─alloc(o)·borrow(f, o)·read(f)·endBorrow(f)·free(o)→ ⊥ | A lent field is read, its holder dies, and the owner frees the value once. | propext, Quot.sound, Classical.choice |
| `lent_twice_released` | l ≠ o ∧ r ≠ o ∧ r ≠ l ⟹ ⊥ ─alloc(o)·borrow(l, o)·borrow(r, o)·read(l)·read(r)·endBorrow(l)·endBorrow(r)·free(o)→ ⊥ | One value in two fields, or in two holders, is freed once. | propext, Quot.sound, Classical.choice |
| `take_moves_owner` | step(own(f), move(f, t)) = own(t) | Taking a field changes the value's one owner from the holder's slot to the taker. | propext |
| `taken_field_not_freed` | f ≠ t ⟹ step(own(t), free(f)) = ∅ | After a take the holder must not free through that slot, so the compiler clears it. | propext |
| `take_needs_no_loan` | step(c, borrow(b, f)) = c′ ⟹ ∀ t. step(c′, move(f, t)) = ∅ | A field can't be taken while anything borrows the value. | propext |
| `taken_freed_once` | ⊥ ─alloc(f)·move(f, t)·free(t)→ ⊥ | A taken field is freed once, by its taker. | propext, Quot.sound |
| `edge_frames` | a′ ≠ a ⟹ h[a ↦ c′](a′) = h(a′) | A step on one allocation changes no other, so a holder moved into another holder keeps its loans and the outer holder lends in turn. | propext |
| `only_free_kills` | live(c) ∧ step(c, a) = c′ ∧ ¬live(c′) ⟹ ∃ o. a = free(o) ∧ c = own(o) | Every death is one free, by the owner, of a value nothing borrows ([MEM-OWNERSHIP-STATIC-SAFETY], transfer and drop). | propext |
| `given_is_gone` | g ≠ t ⟹ ∀ s. step(own(t), a) = ∅ for a ∈ {read(g), borrow(s, g), move(g, s), free(g)} | A value given to an owning parameter, a derived version, a channel or a caller can't be used by its giver again ([MEM-OWNERSHIP-STATIC-PARAMETERS], [MEM-OWNERSHIP-STATIC-SHARING]). | propext, Quot.sound, Classical.choice |
| `moved_once` | s ≠ d ⟹ ⊥ ─alloc(s)·move(s, d)·move(s, d′)→ ∅ | A second `await`, a second `recv` and a second version derived from one source are refused ([MEM-OWNERSHIP-STATIC-FIBERS], [MEM-OWNERSHIP-STATIC-SHARING]). | propext, Quot.sound |
| `join_needs_one_owner` | step(own(k), move(k, m)) = own(k) ⟹ m = k | Paths that meet agree on the owner only if both moved the value or neither did ([MEM-OWNERSHIP-STATIC-PATHS]). | propext |
| `borrow_keeps_owner` | step(c, borrow(b, o)) = c′ ⟹ O′ = O ∧ live′ = live | Any number of read-only borrowers share one owner ([MEM-OWNERSHIP-STATIC-BORROWS]). | none |
| `read_needs_live` | step(c, read(s)) = c′ ⟹ live(c) | Every accepted read is of a live allocation: no use after free. | propext |
| `one_owner_always` | (λ\_. ⊥) ⟶\* h ⟹ ∀ a. \|O(h(a))\| ≤ 1 | No accepted program gives an allocation a second owner. A list that kept an element of a list still alive would be one ([MEM-OWNERSHIP-STATIC-SHARING]). | propext, Quot.sound |
| `part_outlives_holder` | p ≠ q ∧ h(p) = own(f) ∧ h(q) = own(o) ⟹ ∃ h′. h ⟶\* h′ ∧ h′(p) = own(t) ∧ ¬live(h′(q)) | A part taken out of a holder outlives it: a function that returns part of a parameter it owns frees the rest ([MEM-OWNERSHIP-STATIC-PARAMETERS]). | propext |
| `take_on_one_path` | ⊥ ─alloc(f)·move(f, t)·free(t)→ ⊥ ∧ ⊥ ─alloc(f)·free(f)→ ⊥ | A part taken on one path only is freed once on each path: by the taker, or through the holder ([MEM-OWNERSHIP-STATIC-PATHS]). | propext, Quot.sound |
| `literal_needs_no_owner` | ∀ s, d. step(⊥, a) = ∅ for a ∈ {free(s), read(s), move(s, d)} | An arm that yields a literal yields no allocation, so the join frees nothing on that path. | propext, Quot.sound |
| `capture_leaves_frame` | f ≠ c ⟹ step(own(c), free(f)) = ∅ ∧ ⊥ ─alloc(f)·move(f, c)·free(c)→ ⊥ | A capture moved into a closure cell that leaves the function is no longer the frame's to free, and dies once with the cell ([MEM-OWNERSHIP-STATIC-CLOSURES]). | propext, Quot.sound |
| `mixed_join_frees_once` | n ≠ o ⟹ ⊥ ─alloc(n)·read(n)·free(n)→ ⊥ ∧ ⊥ ─alloc(o)·borrow(n, o)·read(n)·free(n)→ ∅ ∧ ⊥ ─alloc(o)·borrow(n, o)·read(n)·endBorrow(n)·free(o)→ ⊥ | A join that makes a value on one path and borrows one on another: the name frees what was made once, frees nothing it borrowed, and the lender frees its own ([MEM-OWNERSHIP-STATIC-PATHS]). | propext, Quot.sound, Classical.choice |
| `cell_write_frees_old` | r ≠ c ⟹ ⊥ ─alloc(c)·borrow(r, c)·free(c)→ ∅ ∧ ⊥ ─alloc(c)·free(c)·read(c)→ ∅ ∧ ⊥ ─alloc(f)·move(f, c)·free(c)→ ⊥ | A cell that is rewritten owns each value in turn: the write frees the old value, so nothing may borrow it across a write, and the fresh value moves in ([MEM-OWNERSHIP-STATIC-BORROWS]). | propext, Quot.sound, Classical.choice |
| `lent_element_not_given` | step(c, borrow(h, o)) = c′ ⟹ ∀ t. step(c′, move(h, t)) = ∅ | A holder can't give away what it only holds lent, so a list literal that lends its elements can't be filtered, sorted or concatenated into a new list ([MEM-OWNERSHIP-STATIC-SHARING]). | propext |
| `shared_element_refused` | s ≠ d ⟹ ⊥ ─alloc(s)·move(s, d)·a→ ∅ for a ∈ {read(s), free(s)} | An element a derived list keeps has left its source, so a source read again is refused ([MEM-OWNERSHIP-STATIC-SHARING]). | propext, Quot.sound |

Here step(c, a) = ∅ means the action is refused, and ⊥ ─a₁·…·aₙ→ ⊥ means the actions are accepted in order from the freed cell and end in it. The axioms are Lean's three standard ones; a proof that needs any other, `sorryAx` included, fails the gate.

**Negative controls.** The gate weakens a guard of the model and requires Lean to reject the proofs: free(o) allowed while a loan stands, move(s, d) allowed while a loan stands, and free(o) allowed from a slot that is not the owner.

**Scope.** The theorems are about the model. They assume the compiler ends each borrow at the borrower's last read and resolves a chain of borrowers to its ultimate lender (`arc/borrows.rs`). That the instructions the compiler emits are a path of this system is proved per emitted function, below, and is open in general.

#### Proofs of compiled ownership code [MEM-OWNERSHIP-STATIC-VERIFICATION-COMPILER]

The regex translators described below are being replaced by the IR to Lean framework ([IR-LEAN](../tooling/IrToLean.md)), which reads the compiler's IR through LLVM's MLIR importer and proves `run_follows_ledger` for every run. It is not in the required `CI` check yet; [its plan](../../plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#proofs-about-the-compilers-output-ir-lean) lists the work left before these translators can be deleted.

`make _test_ownership_proof` compiles the tracked `single_owner.test.osp` regression with the Osprey compiler under test and compiles the production C helpers with Clang at `-O1 -fno-inline` and the ownership allocation shim. The following claims apply to those translations. [Proof gate](../../../scripts/proof/ownership-lowering.sh)

| Checked theorem | Property | Assumptions and scope |
| --- | --- | --- |
| `OwnershipLowering.compiledCollisionRanges`, `compiledCollisionWrite` and `compiledCollisionSurvivors` | In the compiled map collision helper, prefix and suffix retain calls exclude the transferred slot. The final store writes the incoming word at eight times the slot index. On replacement, the suffix length is exactly the old count minus the index minus one. | Lean and the GC, ARC and WASI Osprey kernels check the reflected call arguments and store. Lean also checks the unsigned arithmetic corollary. The caller must supply an index at most the old count and valid storage. The allocator, memcpy and retain helper bodies have separate contracts. Three LLVM mutations change the prefix length, suffix offset and stored word. |
| `OwnershipLowering.compiledSlotRetains` and `compiledSlotWrite` | For all 32 positions in a native list node, a reached managed-copy iteration skips the slot being replaced and retains the word at every other visited index. The final store writes the supplied 64-bit payload at eight times the replacement index in the returned allocation. | The first proof follows the loop comparison to its latch, including the pointer conversion and retain call. The second checks the returning block. Reversing the comparison or zeroing the payload invalidates the respective certificate. |
| `OwnershipLowering.compiledMapMissFrame` | When a recursive HAMT removal reports a miss, the enclosing compiled frame returns null with no release and leaves the miss flag unchanged. This holds for arbitrary parent and child result pointers. | Reflection starts immediately after the recursive call and follows the zero flag through the actual branch and return. Releasing the child result or returning the parent invalidates the certificate. The public map operation still returns its original map on a miss. |
| `OwnershipLowering.compiledFreeNull` | Passing null to the compiled ownership free entry reaches a void return before any heap operation. | Reflection follows the actual argument through the direct call, pointer comparison and branch. The non-null path and recursive child destruction require separate proofs. |
| `OwnershipLowering.compiledCompatibilityReturns` | The compiled entry blocks of `osp_release_unique` and `osp_collect` return immediately for every argument and heap state. | Reflection checks both definitions in the ownership translation unit. Recompiling with a tracked drop invalidates the theorem. `osp_mem_set_finalizer` is live under ownership, so a fiber handle's free runs its finalizer ([MEM-BACKENDS-FINALIZERS]). |
| `OwnershipLowering.compiledGrow` | For every integer list and element, the emitted specialization of `grow` returns the appended list as its only live list root and frees the input root exactly once. | The caller supplies one owned root. The append helper returns a fresh root with persistent-list contents. |
| `OwnershipLowering.compiledGrowWhen` | For both Boolean inputs, the emitted function follows the corresponding path through the join. Enabling append frees the original root and returns the appended list. Disabling it returns the original root alive. | The reflector follows branches, resolves LLVM phi operands by predecessor and preserves null frees. The execution model checks those calls against the compiled runtime guard. Lean checks the resulting loads, frees and return against the ownership semantics. |
| `OwnershipLowering.compiledPairFields` | For any two supplied children, the emitted `pairUp` writes the left and right arguments at words 1 and 2 of its fresh record. Its allocation layout equals that of the compiled 64-bit C masked walk, which reads byte 8, calls the child drop with that pointer, then does the same at byte 16. | The proof specializes the shipped walk at the record size and layout with Clang `-O2`. It assumes two distinct owned children, successful allocation, dispatch to the masked walk and a child drop that preserves the parent and sibling. Recursive deallocation and other record layouts remain open. |
| `OwnershipLowering.compiledResultTake` | On the `Error` arm of the emitted `missing` match, the compiler reads the error payload, clears its field, frees the wrapper once and returns the original payload. When the payload is null it returns a static fallback string. The complete path contains no free of the returned pointer. | Assumes `find` supplies a valid, exclusively owned Result with a nonzero tag and a distinct owned message or null. Both message cases are checked through the actual branch, phi predecessor and stack-slot contents. The behavior of `find`, the success arm and general Result lowering are separate obligations. |
| `OwnershipLowering.compiledResultBorrow` and `compiledResultBorrowUses` | In `missingKept`, the first match borrows the message for its length. The second match formats that same message while the Result remains live, using the static fallback for both reads when the field is null. On success and error, every formatting input is live and initialized, every temporary is freed once, and only the initialized output buffer remains at return. | Both tag branches and both message-presence cases are reflected from the emitted function. The checker assumes a valid owned Result, a valid string or null message, fresh successful allocations, and synchronous, non-owning calls to the known formatting helpers. The proof concerns ownership and pointer use. Formatting capacity and output contents are separate obligations. |
| `OwnershipLowering.compiledChildDrop` | The compiled child-drop function looks up the incoming address and forwards that child and its resolved header. A registry miss returns immediately. For every header state, the proof checks the read at byte 8 and all subsequent actions. An owned child (1) is passed to the worklist push once. A moving child (2) becomes owned without a push. All other states leave the header and worklist untouched. | The proof follows both compiled C functions and assumes a correct registry lookup, a valid header on a hit and the native header layout. The moving state belongs to the current collection handoff protocol. Its proof must change with that protocol when the runtime becomes allocation/free only. Reallocation and destruction of queued descendants remain open. |
| `OwnershipLowering.compiledWorklistPush` | With spare capacity, the compiled push writes the incoming address to the old top slot, increments the depth once and stays within capacity. | The existing buffer has valid storage for its declared capacity of 64-bit addresses. The growth branch has separate obligations. |
| `OwnershipLowering.compiledPairQueue` | For every starting depth with two spare slots, the emitted constructor and specialized C destruction walk agree on the layout. The resolved owned-child drops write the left address at byte `8 × top` and the right at `8 × (top + 1)`, in that order. | The trace composes the reflected field writes, loads, child-header checks and worklist stores. It assumes valid registry hits for two separately owned children, correct dispatch and exclusive access to the worklist. The push/pop theorem below covers the next removal. Reclaiming the entire reachable object graph remains open. |
| `OwnershipLowering.compiledGrowthBytes` | For every native 64-bit worklist capacity, the compiled size calculation requests 2,048 bytes on first use, doubles the existing slot count when the byte count fits, and returns zero on overflow. Lean checks that the unsigned shift produces a defined result on the selected path. | The C caller treats zero as exhaustion before calling `realloc`. Successful reallocation, preservation of existing entries and eventual reclamation remain separate obligations. |
| `OwnershipLowering.compiledPop` and `compiledPushPop` | A nonempty destruction-loop iteration decrements the depth and passes the address at that new top to the body dispatcher. For any valid worklist with spare capacity and any child address, a compiled push followed immediately by a compiled pop returns that child and restores the previous depth. | The model reads the worklist by byte offset. Reflection checks the loop entry, predecessor-selected depth, empty exit and depth reload after dispatch. Exclusive access and valid native storage are assumed. |
| `OwnershipLowering.compiledBodyReclaim` | Every normally returning path through the compiled body dispatcher calls `arc_free_or_recycle` exactly once on its input body. Header reads and any call to a child scanner precede reclamation. | All branch successors are included. This ordering property assumes defined header reads and returning helpers. The scanner chosen for each layout, the internals of reclamation and termination of the whole destruction loop are separate obligations. |
| `OwnershipLowering.compiledLiveDebit` and `compiledReclaimPrefix` | Before pooling or returning a body, the compiled helper reads its unsigned 32-bit size at header offset 12. With tracking enabled it subtracts one live object and the zero-extended size from live bytes. With tracking disabled it preserves both counters. It then writes zero at header offset 8. | Quantified over both tracking modes, all header words and both 64-bit counter values. Arithmetic wraps as in LLVM. The header is the valid pointer returned by `arc_hdr(body)`. The theorem covers the unconditional prefix through the state store. Correct initial totals, absence of underflow on reachable executions and the eventual disposition of the block remain open. |
| `OwnershipLowering.compiledLiveCredit` and `compiledAccountingRoundTrip` | The native allocation accounting helper adds one object and its size, setting peak bytes to the larger of the prior peak and the new unsigned byte total. With tracking disabled it preserves all three counters. Crediting the unsigned size at header offset 12 and then executing the compiled reclamation prefix restores both original live counters for every initial counter value. | The composition assumes the same tracking mode and size at both calls, valid header access, and no intervening counter updates. All arithmetic uses 64-bit words. The peak compares the wrapped sum. This result does not establish that all allocations eventually reach the matching free. |
| `OwnershipLowering.runtimeRootOrigins` | On every defined execution returning normally, the header returned by list append or prepend originates at `osp_alloc_tagged_noinit`; the header returned by map set originates at `osp_arc_calloc`. | The reflector follows SSA definitions, return sites, helper calls and all incoming phi values in the compiled C. The allocator supplies fresh storage. The theorem establishes address origin; header survival, child ownership and collection contents require additional proofs. |
| `OwnershipLowering.renderedStringOrigin` | A non-null return of the Osprey-generated erased-string renderer originates at the tagged allocator. The proof follows the renderer's call into the compiled C string helper. | Null represents an allocation failure. The result concerns pointer origin on a normal return; the allocator contract, string contents and the rest of the descriptor dispatch remain assumptions or separate obligations. |
| `OwnershipLowering.stringResultOrigins` | Every non-null return of concatenation, take, drop, substring, upper/lower case, all three trim operations, reverse, replace, repeat, left/right padding and construction from a code point originates at the tagged allocator. | Lean checks every reflected return alternative for each of the 15 compiled runtime operations. The claim covers address origin on defined, normally returning executions. String contents, bounds safety and allocation lifetime are separate obligations. |

The gate requires each exported certificate to have exactly its declared axiom dependencies under the GC, ARC and WASI builds of Osprey's proof kernel. The accounting round trip uses the pinned Lean bit-vector cancellation lemma `BitVec.add_sub_cancel`, which depends on propositional extensionality (`propext`). Every other theorem in the table above must report zero axioms. These are three hosts replaying the same theorem about the inspected IR. Negative controls remove, duplicate or advance a free, select a freed input at a join, or change a C return to alias the input list, the borrowed string or the left concatenation operand. The gate also inverts the null guard, stores the left child twice, clears one layout bit and removes one child-drop call, duplicates a worklist push and leaves a moving child in its old state, and writes a queued child one slot too far. Reducing the maximum safe growth capacity by one must fail at the growth theorem. Reading from the pre-decrement top and duplicating the reclaim call must fail their respective theorems. Duplicating a constructor argument must also break the composed worklist theorem. Omitting either counter store, charging the state field as the size, or marking the body live must break the accounting proofs. Doubling the allocation credit or skipping the peak update must break the credit theorem. Doubling the credit or omitting the byte debit must independently break the round trip. Leaving the message attached, freeing it before the return or returning null in place of the static fallback must break the Result theorem. Detaching a borrowed message between reads, freeing its parent early, leaking a formatting buffer, returning an unwritten buffer or substituting the fallback for a present message must break the corresponding borrow theorem. Each control must reach Lean and fail at its violated theorem.

The LLVM-to-MLIR translator also checks the whole emitted `relabel` record update in `OwnershipRecord.lean`. For four distinct owned leaves and any scalar field value, Lean checks that the new record keeps the item and names, takes the new label, preserves the scalar, and frees the old label and record. Freeing the returned record then leaves no live heap allocation. Removing a source-field clear or dropping a child bit from the new layout invalidates `compiledRelabel`. This theorem uses the native-width `LlvmSubset` layout and its modeled allocator and recursive free. Osprey’s GC, ARC and WASI kernels independently replay `compiledRelabelLedger`: every successful modeled execution starting from this heap has a ledger-valid trace and ends in a safe ledger state. Its declared dependencies are `Quot.sound` and `propext`. Independent Osprey replay of the exact execution result remains open.

For the emitted pointer specialization of `fn keep(box) = box`, `OwnershipRecord.compiledIdentity` checks the exact return address and the entire observable heap in the LLVM subset. Start with one live eight-byte raw allocation with arbitrary modeled cells. The call returns that allocation alive with every cell unchanged and no additional heap blocks. Pinned Lean and the GC, ARC and WASI builds of Osprey’s proof kernel check this equality with `propext` as its sole reported axiom. Inserting a free immediately before the return preserves the return address but invalidates the theorem.

For the emitted `foeName` field take, Lean checks that the returned name preserves every caller-supplied cell, while the parent record, its sibling box and the nested object die. The input heap has four distinct allocations and any scalar health value. The GC, ARC and WASI kernels replay `compiledFieldTransfer`, checking the straight-line load, clear, parent free and return against the translated SSA operands with zero axioms. Omitting the field clear or the parent free breaks both the execution and operand theorems. Independent Osprey replay of the full heap equality remains open.

Shipping the ownership backend requires correspondence between the checker and emitted paths for every supported lowering. Outstanding obligations include preservation of live lenders through fields and closures, cleanup on every continuation exit, transfer across fibers, and the last-use space bound. [Ownership delivery plan](../../plans/safety/memory-safety-and-compile-time-ownership.md)

### Inferred borrows [MEM-OWNERSHIP-STATIC-BORROWS]

A `let` that names a value another binding owns, such as a field of a record
or an alias of a parameter, borrows it: the new binding holds no reference and
frees nothing. Every binding the value was read from stays alive until the
borrower's last read, so the owner is freed after the borrower, never before.

A read from a list or a map lends the same way: the Result that `listGet`,
`mapGet` or an index gives holds the element without owning it, because the
collection still does. Reading it, matching on it and taking its value with
`?:` are accepted; binding or returning the Result itself needs an owner.

A value read out of something the statement itself made that does not own
it, as in `let got = Wrap { inner: made }.inner` while `made` is still read,
borrows too: the binding keeps everything the statement made until its own
last read, and borrows from every binding the statement mentions. A temporary
that owns the field gives it up instead ([MEM-OWNERSHIP-STATIC-PATHS]).

A binding can't borrow a value read from a `mut` binding or a file-scope
binding, which can be replaced while the borrower still reads it, and is
refused as needing a second owner.

**Lent Results.** `Success { value: made }` and `Error { message: cause }`
hold their value and error payload the same way a record holds a field: a
binding at its last use moves in, a fresh value is owned, and a binding that is
read again is lent and left out of the Result's drop walk. A Result that lends
can be read, matched and passed to a function; it can't be returned, stored or
sent. Proved: `lent_pins_owner`, `lent_field_not_freed`, `lent_then_released`.

**Lent list literals.** A list literal bound to a name, whose elements are
all bindings or fields of them and one of which is read again, holds its
elements without owning them, like a record with lent fields: `let both =
[made, other]`. It borrows from those bindings, which outlive its last read.
It can be read, indexed, walked, passed to a function and held lent in another
value; it can't be returned, sent or stored to outlive them, and no list can
be derived from it. Its runtime form marks its elements as not its own, so
nothing it is copied into counts or frees them. Proved: `lent_then_released`,
`lent_twice_released`, `lent_element_not_given`.

**File-scope cells.** A file-scope `mut` that a handler arm rewrites lives in
a cell the entry's frame owns. Module storage holds the cell's address without
owning it, because that frame outlives every function. A write moves a fresh
value into the cell and frees the value it replaces; a value that is not fresh
is refused. A function reads the cell where it is and can't return or keep
what it holds. Proved: `cell_write_frees_old`. A borrower can be
read and passed to functions. Storing it, returning it or handing it to a
fiber needs an owner and is refused. Proved in the ledger model
([MEM-OWNERSHIP-STATIC-MODEL]): `borrow_keeps_owner`, `lent_pins_owner`,
`step_preserves`.

**Lent fields.** A record or union constructor whose field is written as a
binding, or a field of one, moves the value in when that is the binding's last
use. Otherwise the new value holds the field without owning it: the binding
keeps its one reference, the new value frees nothing through that field, and
every binding it holds a field of stays alive until the new value's last read.
This is the read-only borrow of [Boyland 2001] and the second-class value of
[Osvald 2016], inferred per field: `Pair { left: made, right: made }` and
`Wrap { inner: made }` followed by a read of `made` are both accepted. A value
with a lent field can be bound in the scope that made it, read, matched,
passed to a function that borrows it and stored in another constructor, which
then lends in turn. It can't leave that scope: returning it, binding it at file
scope, giving it to an owning parameter or a fiber, or yielding it from one arm
of a `match` beside an arm that yields a new value is refused. A field written
as any other expression is a fresh value and moves in. When that fresh value
itself holds a lent field, as in `Outer { wrap: Wrap { inner: made } }`, the
new value owns it and lends in turn. A refusal of a lending value names the
binding it holds. Proved: `lent_pins_owner`, `lent_field_not_freed`,
`lent_then_released`, `lent_twice_released`, `edge_frames`.

A top-level function used as a value is a constant cell: nothing owns it and
nothing frees it, so storing it anywhere needs no owner.

### Owned parameters [MEM-OWNERSHIP-STATIC-PARAMETERS]

Each managed parameter has a compiler-inferred mode. A borrowed parameter
is valid for the call and cannot escape it. A consuming parameter transfers
its owner into the function. Returning a parameter, storing it in an owned
result or using it to derive a new collection can require a consuming mode.
The caller supplies a fresh value or an owner at its last use. The callee
transfers or frees it on every path. A function that returns part of a
parameter, a field of it or what a pattern binds out of it, takes that part
and frees the rest, so it owns the parameter too (proved:
`part_outlives_holder`); a part that is a plain number is copied and the
parameter stays borrowed. A later read by the caller is refused (proved:
`given_is_gone`):

```text
main.osp: 13:4: ownership: `made` needs a second owner in `main`: it is given to a function that takes ownership of it; it is read again at 14:4 [MEM-OWNERSHIP-STATIC]
```

Under `--memory=arc` a function owns a parameter it returns, stores or derives
a collection from, and only lends one whose fields it copies: a copied field is
retained either way, so owning the record would add a retain and a release to
each call. That holds only while nothing is reused: a parameter the function
rebuilds must be owned for its block to be reused ([MEM-REUSE-WHEN](#when-a-block-is-reused-mem-reuse-when)),
and its kept fields then move with it and are not counted at all.

The compiler checks the parameter modes and result ownership at each call
boundary. Every possible target of an indirect call must satisfy the same
contract, including when a closure stores arguments for later application.
If the call cannot establish a consuming contract, it can lend arguments
only to targets proved to keep those borrows within the call. Host calls use
the ownership contract declared by their ABI. A borrow and a move of
aliases to the same allocation may coexist only if the borrow is proved
dead before the callee can free or reuse the allocation.

The current lowering infers consuming modes for eligible functions called
directly by name in an executable. A generic function's modes are inferred
from its body once and hold for every type it is called at; under
`ownership` such a function is emitted as a real function per set of
argument types, when its return type has a concrete representation, so the
callee can take what it is given. A generic function whose return type is a
bare type variable is still expanded in its caller and borrows. A list
literal given to a consuming parameter is moved, never lent. Indirect and
host entry points use borrowed parameters where supported. ARC also uses the inferred modes
to reduce count updates. This contract requires agreement at the call
boundary even when the source function type carries no ownership modes.

### Moves on one path [MEM-OWNERSHIP-STATIC-PATHS]

A binding may be given away where no path through the statement reads it
twice and nothing reads it afterwards. When only some paths give it away, as
when one arm of a `match` stores or returns it, the binding is released on the
other paths and not on that one. Proved: `join_needs_one_owner`,
`only_free_kills`.

**Joins that borrow.** When some paths make a value and another can only
borrow one, the join borrows: `items[0] ?: Box { text: "none" }`,
`mapGet(labels, key) ?: "no${n}"`, and a `match` whose arms yield an element
or build one. Each value an arm made stays with the statement and is freed
when the statement ends. A `let` that names such a join keeps everything the
statement made until the name's last read, and borrows from every binding the
statement mentions, so whichever path ran the value lives as long as the
name. The name can be read, lent to a call or held lent in a value; it can't
be returned, given to an owning parameter or derived from, because on one
path it is not the function's to give. Proved: `mixed_join_frees_once`,
`take_on_one_path`.

**Taking a field.** A value the function made and never named has one owner,
so what it holds has one owner too. A field read out of it can take the
reference the value held: `make(n).name`, `make(n).box.text`, and a field a
`match` on a temporary binds, as in `match attempt(n) { Done { result } =>
result }`. The field's slot is cleared and the value is freed later without
it, so the field can be returned, bound, stored or yielded by an arm with no
second owner. This is the owned projection of [Ullrich 2019] and the drop
specialization of [Reinking 2021], with the count removed. The same
holds for a value the function owns under a name, a binding or an owned
parameter, at its last read: `let who = made.name` where nothing reads `made`
again, and `fn show(outcome) = match outcome { Done { result } => result }`. The
error of a `Error` is a field of its Result and is taken the same way. A
record update `base { field: value }` takes each field it keeps out of a base
nothing reads again, and a function that updates a parameter owns it; a base
that is read again, in the update's own new fields included, is refused.
It applies only where nothing reads that field again: a pattern binding read
twice, or read after the take, keeps borrowing; so does a field of a binding
that is read again, a field of a value that only lends it, and a read inside
a loop body of a value made outside it. When only some arms take the part,
the other arms free it with the holder; an arm that yields a literal needs no
owner. Proved: `take_moves_owner`, `taken_field_not_freed`,
`take_needs_no_loan`, `taken_freed_once`, `take_on_one_path`,
`literal_needs_no_owner`.

### Rules for shared values [MEM-OWNERSHIP-STATIC-RULES]

These are decided. The checking mode enforces the ones stated under "What is
refused"; the rest are the contract the remaining phases build.

- **Persistent collections [MEM-OWNERSHIP-STATIC-SHARING].** Two live versions
  of a list or map are refused. An operation that derives a new version takes
  its argument by move when that is the argument's last use, and may then
  update it in place; when the argument is used again afterwards the program
  is refused. The compiler never inserts a copy, because a hidden copy of a
  whole collection would make cost unpredictable. `filterList`,
  `listSortBy`, `mapKeys` and `mapValues` build new nodes but keep the
  source's elements, so a source whose elements have owners is taken the same
  way; a collection of plain numbers is filtered, sorted or listed while it is
  still read. A list literal whose elements have owners takes the runtime
  layout where it is bound, so no later copy holds them a second time.
  Proved: `given_is_gone`, `moved_once`, `one_owner_always`,
  `shared_element_refused`.
- **Fibers and channels [MEM-OWNERSHIP-STATIC-FIBERS].** Ownership transfers to
  exactly one side. `spawn` moves the managed values its body captures into the
  fiber. `await` moves the result to the awaiting side, so a fiber whose result
  is managed is awaited once and a second `await` is refused. `send` moves a
  value into the channel and `recv` moves it out (proved: `moved_once`,
  `given_is_gone`). This replaces the runtime
  co-ownership of [MEM-FIBER-ISOLATION] under this backend. The sender must
  have no surviving local borrow that outlives the handoff. Pony's isolated
  capability provides a precedent for reasoning about aliases when a value
  crosses a concurrency boundary. [Deny Capabilities for Safe, Fast Actors (AGERE! 2015)](https://soft.vub.ac.be/AGERE15/papers/AGERE_2015_paper_10.pdf)
- **Handles [MEM-OWNERSHIP-STATIC-HANDLES].** A `Fiber<T>` or `Channel<T>`
  handle is the one value a program may share. A fiber exists to be awaited
  from somewhere else and a channel to be used by several fibers, so the
  ledger does not refuse a handle's second owner: it emits
  `osp_ownership_share`, and each owner still frees the handle once. The
  backend counts a handle's sharers in its header word (`OSP_OWN_HELD + n`),
  and only the last free runs the finalizer and frees the block. Accepted code
  still never calls `osp_retain` or `osp_release`. A handle carries no payload
  the program can read, so sharing one aliases nothing the ledger tracks; what
  crosses a channel still moves. Rust's channels have the same shape: the
  endpoints are counted, the messages are moved. The sharer count is the
  holder count of [CONCURRENCY-FIBER-LIFETIME](../language/0011-LightweightFibersAndConcurrency.md#fiber-lifetime-concurrency-fiber-lifetime),
  proved with Osprey's proof kernel (`share_is_acquire`, `free_is_release`,
  `free_last_iff`). `osp_ownership_share` on any other block is a compiler
  fault: the block is kept to exit and the exit report counts it.
- **Closures and effects [MEM-OWNERSHIP-STATIC-CLOSURES].** A closure that
  outlives the scope it is written in owns the managed values it captures, so
  capturing is a move and must be the captured binding's last use. A closure
  applied only inside that scope borrows them. Built: a closure written as an
  argument of a call to an Osprey function borrows what it captures. Its cell
  dies with the calling statement and the callee can't keep a parameter, so
  the cell owns none of its captures; binding, storing or returning it is
  refused. A list literal written as an argument lends the same way: it holds
  its elements, closures included, without owning them. Built: any other closure
  literal takes each capture at that binding's last use and holds it lent
  otherwise, so a closure bound to a name, captured by a second closure or
  stored in a record can read bindings the scope still uses; it then can't
  leave that scope. Built: a function whose result is a closure over one of
  its parameters owns that parameter, so the closure's cell takes it and the
  closure can be returned; the caller gives the argument up (proved:
  `capture_leaves_frame`). A `spawn` body never lends. Built: a handler region
  lends what its arms capture, because the region ends inside the scope that
  owns them; a value `perform` lends that an arm keeps in a cell is copied
  first, as in `fault = "${op}"`.
  `perform` lends its arguments to the handler until it resumes, and the
  resumed value moves to the performer. The [target error model](../../plans/safety/error-model.md)
  requires exact-once `finally` and ownership release when a continuation is
  abandoned ([`Draft7AdversarialProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/Draft7AdversarialProofs.lean)). Multishot is deferred ([MULTI-DEFERRED](../language/0017-AlgebraicEffects.md#multiplicity--multi-axis)); if it
  returns, `ownership` must still reject `control many`, because resuming twice would duplicate owned values
  ([Tang 2024](https://www.research.ed.ac.uk/files/407801113/Soundly_Handling_TANG_DOA07112023_VOR_CC_BY.pdf);
  van Rooij & Krebbers, POPL 2025; [`ErrorModelKernelProofs.lean`](../../../src/toolchain/benchmarks/proof/error-model/ErrorModelKernelProofs.lean)).
- **Host libraries [MEM-OWNERSHIP-STATIC-HOSTS].** A managed result returned
  over the C ABI belongs to the host, which hands it back through the
  exported release function exactly once. Arguments a host passes are lent
  for the call. An exported global is owned by the module and lent to every
  caller. The rule is the same for WASM, iOS, Android and Python hosts.
- **Diagnostics [MEM-OWNERSHIP-STATIC-ADVICE].** With no annotation syntax,
  there are two changes a refused program can make: make the use that needs
  ownership the last use of the value, or build a separate value for that
  use. The diagnostic names the value and the use so either change is local.

### Research synthesis [MEM-OWNERSHIP-STATIC-BASIS]

No single published system gives a functional language static memory safety with no annotations, no leaks and predictable space. Each line of research below solved one part. This section states what each established, the rule Osprey takes from it, and what Osprey leaves out. References are listed once, under [MEM-OWNERSHIP-STATIC-REFERENCES](#references-mem-ownership-static-references).

| Line of research | What it established | What Osprey takes | What Osprey leaves out |
| --- | --- | --- | --- |
| Linear and affine types [Wadler 1990; Baker 1992; Bernardy 2018] | A value used at most once needs no collector, and can be updated in place. | One owner per value, moved at its last use ([MEM-OWNERSHIP-STATIC-PATHS]). A value never read is dropped by its owner, so the discipline is affine. | Linearity written in types. Osprey infers it per binding. |
| Uniqueness and in-place update [Barendsen 1996; Lorenzen 2023; Lorenzen 2024a; Marshall 2024] | A unique value can be overwritten without the program observing it. A function can be checked to reuse its argument and allocate nothing. | One live version of a list or map; a derived version takes its source ([MEM-OWNERSHIP-STATIC-SHARING]). | Uniqueness attributes in types, and an `fip` keyword. |
| Alias control [Clarke 1998; Boyland 2001; Boyland 2003] | Aliases are safe when they can't outlive or bypass the owner. A borrowed unique value is unusable by its owner's writers until the borrow ends. Read permissions can be split and rejoined. | Any number of read-only borrows of one owner; the owner is freed after the last of them ([MEM-OWNERSHIP-STATIC-BORROWS]). | Ownership parameters on types, and fractional permissions as syntax. |
| Regions [Tofte 1997; Grossman 2002; Fluet 2006] | Lifetimes can be inferred as nested regions and checked statically. | A borrow's lifetime is an inferred region that ends at the borrower's last read. | Region variables in types, and region-wide deallocation: a region frees late, at its end. |
| Rust and its formal models [Matsakis 2017; Weiss 2019; Pearce 2021; Jung 2018; Jung 2020; Villani 2025; Ho 2022] | Ownership with borrowing is practical at scale, and is sound when proved against a model. Borrows should end at last use, not at scope end. Unsafe code needs an aliasing model of its own. | Moves, last-use borrows, refusal of a borrow that outlives its owner, a proof obligation at each runtime boundary ([MEM-OWNERSHIP-STATIC-SAFETY]). | Lifetime parameters, mutable borrows, `unsafe`, and reference-counted escape hatches. See [MEM-OWNERSHIP-STATIC-BEYOND-RUST](#beyond-rust-mem-ownership-static-beyond-rust). |
| Precise reference counting [Reinking 2021; Ullrich 2019; Lorenzen 2022] | Ownership can be inferred from last uses, and a program can be garbage free: it retains only live values. Parameter modes can be inferred. Borrowing can raise peak memory without bound. | The ledger is the Perceus analysis with `dup` made an error. Owned parameters are inferred ([MEM-OWNERSHIP-STATIC-PARAMETERS]). | Run-time counts. The space bound is not yet met, see below. |
| Second-class values and modes [Osvald 2016; Lorenzen 2024b] | A value that can't be stored or returned can't escape, with no lifetime written. | Lent closures, lent list literals, `...rest` views and collection reads ([MEM-OWNERSHIP-STATIC-CLOSURES]). | Mode annotations on types and bindings. |
| Isolation between threads [Clebsch 2015; Fähndrich 2006] | A value that moves between threads of control, leaving no alias behind, needs no lock and no shared count. | `spawn`, `await`, `send` and `recv` move ([MEM-OWNERSHIP-STATIC-FIBERS]). | Capability annotations and a separate exchange heap. |
| Effects and linearity [Tang 2024] | A handler may drop or re-run a continuation, so a linear value captured by one is unsound unless the operation is known to resume at most once. | `control abort` and `control once` release owned values on exit; multishot is deferred ([MULTI-DEFERRED](../language/0017-AlgebraicEffects.md#multiplicity--multi-axis)) and a future `control many` stays rejected under `ownership` ([MEM-OWNERSHIP-STATIC-CLOSURES]). | A linearity annotation on operations. `abort` and `once` already say it. |
| Mutable value semantics [Racordon 2022] | Single-owner collections with no references in the language, copying when a value is used twice. | Values with no observable sharing. | The implicit copy. Osprey refuses the second use so that cost stays visible. |
| Fully inferred reclamation [Proust 2017] | Frees can be inferred with no annotation, scanning at run time where the analysis is imprecise. | No annotations, ever. | The run-time scan. Osprey refuses the program, which still runs under `gc` or `arc`. |

The findings this design rests on most, in their authors' words:

| Published finding | Osprey design consequence |
| --- | --- |
| Reinking et al. describe precise reference counting as freeing an object “as soon as no more references remain.” [Perceus, §2.2 (Microsoft Research)](https://www.microsoft.com/en-us/research/wp-content/uploads/2021/06/perceus-pldi21.pdf) | Account for live borrows when proving a last use. A field or closure can still read an allocation after its owner's last direct read. |
| Ullrich and de Moura describe “a heuristic for automatically inferring borrow annotations.” [Counting Immutable Beans, abstract (Karlsruhe Institute of Technology)](https://pp.ipd.kit.edu/uploads/publikationen/ullrich19counting.pdf) | Infer argument modes and verify each call against its callee's contract. |
| Lorenzen and Leijen show that “borrowing can increase the memory usage of a program by an arbitrary amount.” [Reference Counting with Frame Limited Reuse, §4.2 (Microsoft Research)](https://www.microsoft.com/en-us/research/wp-content/uploads/2023/07/flreuse.pdf) | Measure peak live bytes while a consuming traversal builds its output. A zero exit count alone cannot detect prolonged retention. |
| Tang et al. explain that “effect handlers allow continuations to be discarded (e.g. for exceptions) or invoked more than once (e.g. for backtracking).” [Soundly Handling Linearity, abstract (University of Edinburgh)](https://www.research.ed.ac.uk/files/407801113/Soundly_Handling_TANG_DOA07112023_VOR_CC_BY.pdf) | Dropping a continuation must release its owners. Repeated resumption requires proof that it preserves ownership and borrow lifetimes. |

### Beyond Rust [MEM-OWNERSHIP-STATIC-BEYOND-RUST]

Rust is the reference point for static ownership. This backend has to do better than Rust on each property below. Each states Rust's documented position, Osprey's rule, and whether the rule is built.

- **No annotations. Built.** Rust infers lifetimes inside a function body and requires them in signatures [Matsakis 2017]. Osprey writes none anywhere: owners, borrows and parameter modes are inferred.
- **No leaks. Built for accepted programs, tested, not proved.** Rust does not guarantee that destructors run: `mem::forget` is safe, and a cycle of `Rc` leaks [Rust RFC 1066]. Osprey has no way to forget a value and the heap is acyclic ([MEM-ACYCLIC]), so every owner is released. Each accepted regression must exit with no live object.
- **No unsafe code in the language. Built.** A study of every Rust memory-safety CVE found that "all memory-safety bugs require unsafe code" [Xu 2021], and unsafe features are used extensively in published crates, most of all for interoperation [Astrauskas 2020]. Osprey source has no such construct in a safe build. What is trusted is the C runtime and each `extern` declaration, held to [MEM-OWNERSHIP-STATIC-SAFETY]. The one exception is specified, not built: an [output hook](Targets.md#output-hooks-target-hook) replaces compiler output only when the compiler is run with `--unsafe`, and a safe build ignores it ([TARGET-UNSAFE](Targets.md#unsafe-mode-target-unsafe)).
- **No aliasing model to obey. Built.** Rust needs Stacked Borrows or Tree Borrows to say which unsafe programs are defined [Jung 2020; Villani 2025]. Osprey values are immutable, so read-only borrows never conflict, and a `mut` binding, the only thing that changes, can't be borrowed.
- **Freed at the last use. Built for owners.** Rust runs a destructor at the end of the binding's scope. Osprey releases an owner after its last read, the garbage-free property of [Reinking 2021]. A borrowed argument still lives for the whole call, see below.
- **Refusal never changes a program. Built.** A Rust program the borrow checker refuses must be rewritten, often with `Rc<RefCell<T>>`, which moves the check to run time and can panic. A program `ownership` refuses compiles unchanged under `gc` or `arc` and gives the same output ([MEM-OPAQUE]).
- **Continuation multiplicity.** Multishot is deferred ([MULTI-DEFERRED](../language/0017-AlgebraicEffects.md#multiplicity--multi-axis)). Exact-once cleanup for abort and discard is tracked in the [error model plan](../../plans/safety/error-model.md).
- **In-place update. Partly built, overdue.** A new value whose source is at its last use overwrites it [Lorenzen 2023]. Built for appending, prepending and dropping in a list accumulator and for `mapSet` of a key the map has. Missing for records, unions, whole-list operations and every other map change ([MEM-REUSE-SHAPES](#what-must-be-reused-mem-reuse-shapes)). Rust overwrites a value where the program says so, with `&mut`; Osprey has to find it.
- **A proof of the shipped checker. Built for the model, open for the lowering.** Rust's proofs are of models: λRust [Jung 2018], Oxide [Weiss 2019] and Featherweight Rust [Pearce 2021], not of `rustc`. Osprey's ledger is a mechanised transition system whose accepted paths are proved to keep one owner per allocation and a live lender for every borrow, with a theorem for each lowering rule, replayed by Osprey's own proof kernel ([MEM-OWNERSHIP-STATIC-MODEL]). The emitted code of selected functions is proved against it ([MEM-OWNERSHIP-STATIC-VERIFICATION-COMPILER]). Open: that every function the compiler emits is a path of the model. The backend is not declared shipped without it.
- **A space bound. Not built.** [Lorenzen 2022] show that unrestricted borrowing can raise peak memory by an arbitrary amount and define the frame-limited bound that avoids it. Osprey must meet that bound: a value at its last use is given to a callee that can free it earlier. Until then, benchmarks report peak live bytes for `ownership` beside `gc` and `arc`, separately from exit-time leaks.

**Not built.** `ownership` accepts 140 of the 342 programs in the test corpus. The corpus run holds both sets: the 140 listed in `src/osprey/tests/OWNERSHIP_ACCEPTED.txt` must match their goldens with nothing live, natively and, where the target runs them, on each cross target, and the other 202 must be refused by the checker by name, so no program is ever built wrong or dropped from the count in silence. Still refused, each tracked in the memory safety plan: a `control` handler that resumes at most once, and closures over handler state; `spawn`, `await`, `send` and `recv` of managed values; a caller that reads an argument again after a function that returns part of it; anonymous records and nested list literals that hold a value still read; the erased `any` box; a record update whose new fields read its base. Two live versions of one collection are refused by rule and stay refused. In-place update is partly built ([MEM-REUSE](#in-place-reuse-mem-reuse)); the frame-limited space bound is decided and not built. The C runtime still counts when the list and map runtimes copy elements; accepted compiled code never does.

**Where Rust is ahead today.** Rust accepts far more programs. It has mutable borrows, and it records ownership in types, so functions passed as values and library boundaries are checked against a signature. Osprey infers ownership from the bodies of one executable, so those two keep borrowed parameters ([MEM-OWNERSHIP-STATIC-PARAMETERS]). Rust's models are proved; Osprey's ledger is tested.

### References [MEM-OWNERSHIP-STATIC-REFERENCES]

- [Astrauskas 2020] Astrauskas, Matheja, Poli, Müller, Summers. "How Do Programmers Use Unsafe Rust?" OOPSLA 2020. [doi:10.1145/3428204](https://doi.org/10.1145/3428204)
- [Baker 1992] Baker. "Lively Linear Lisp: 'Look Ma, No Garbage!'" ACM SIGPLAN Notices 27(8), 1992. [doi:10.1145/142137.142162](https://doi.org/10.1145/142137.142162)
- [Barendsen 1996] Barendsen, Smetsers. "Uniqueness Typing for Functional Languages with Graph Rewriting Semantics." Mathematical Structures in Computer Science 6(6), 1996. [doi:10.1017/S0960129500070109](https://doi.org/10.1017/S0960129500070109)
- [Bernardy 2018] Bernardy, Boespflug, Newton, Peyton Jones, Spiwack. "Linear Haskell: Practical Linearity in a Higher-Order Polymorphic Language." POPL 2018. [doi:10.1145/3158093](https://doi.org/10.1145/3158093)
- [Boyland 2001] Boyland. "Alias Burying: Unique Variables without Destructive Reads." Software: Practice and Experience 31(6), 2001. [doi:10.1002/spe.370](https://doi.org/10.1002/spe.370)
- [Boyland 2003] Boyland. "Checking Interference with Fractional Permissions." SAS 2003. [doi:10.1007/3-540-44898-5_4](https://doi.org/10.1007/3-540-44898-5_4)
- [Clarke 1998] Clarke, Potter, Noble. "Ownership Types for Flexible Alias Protection." OOPSLA 1998. [doi:10.1145/286936.286947](https://doi.org/10.1145/286936.286947)
- [Clebsch 2015] Clebsch, Drossopoulou, Blessing, McNeil. "Deny Capabilities for Safe, Fast Actors." AGERE! 2015. [doi:10.1145/2824815.2824816](https://doi.org/10.1145/2824815.2824816)
- [Fähndrich 2006] Fähndrich, Aiken, Hawblitzel, Hodson, Hunt, Larus, Levi. "Language Support for Fast and Reliable Message-Based Communication in Singularity OS." EuroSys 2006. [doi:10.1145/1217935.1217953](https://doi.org/10.1145/1217935.1217953)
- [Fluet 2006] Fluet, Morrisett, Ahmed. "Linear Regions Are All You Need." ESOP 2006. [doi:10.1007/11693024_2](https://doi.org/10.1007/11693024_2)
- [Grossman 2002] Grossman, Morrisett, Jim, Hicks, Wang, Cheney. "Region-Based Memory Management in Cyclone." PLDI 2002. [doi:10.1145/512529.512563](https://doi.org/10.1145/512529.512563)
- [Ho 2022] Ho, Protzenko. "Aeneas: Rust Verification by Functional Translation." ICFP 2022. [doi:10.1145/3547647](https://doi.org/10.1145/3547647)
- [Jung 2018] Jung, Jourdan, Krebbers, Dreyer. "RustBelt: Securing the Foundations of the Rust Programming Language." POPL 2018. [doi:10.1145/3158154](https://doi.org/10.1145/3158154)
- [Jung 2020] Jung, Dang, Kang, Dreyer. "Stacked Borrows: An Aliasing Model for Rust." POPL 2020. [doi:10.1145/3371109](https://doi.org/10.1145/3371109)
- [Lorenzen 2022] Lorenzen, Leijen. "Reference Counting with Frame Limited Reuse." ICFP 2022. [doi:10.1145/3547634](https://doi.org/10.1145/3547634)
- [Lorenzen 2023] Lorenzen, Leijen, Swierstra. "FP²: Fully in-Place Functional Programming." ICFP 2023. [doi:10.1145/3607840](https://doi.org/10.1145/3607840)
- [Lorenzen 2024a] Lorenzen, Leijen, Swierstra, Lindley. "The Functional Essence of Imperative Binary Search Trees." PLDI 2024. [doi:10.1145/3656398](https://doi.org/10.1145/3656398)
- [Lorenzen 2024b] Lorenzen, White, Dolan, Eisenberg, Lindley. "Oxidizing OCaml with Modal Memory Management." ICFP 2024. [doi:10.1145/3674642](https://doi.org/10.1145/3674642)
- [Marshall 2024] Marshall, Orchard. "Functional Ownership through Fractional Uniqueness." OOPSLA 2024. [doi:10.1145/3649848](https://doi.org/10.1145/3649848)
- [Matsakis 2017] Matsakis et al. "Non-Lexical Lifetimes." Rust RFC 2094, 2017. [rust-lang.github.io/rfcs/2094-nll.html](https://rust-lang.github.io/rfcs/2094-nll.html)
- [Osvald 2016] Osvald, Essertel, Wu, González Alayón, Rompf. "Gentrification Gone Too Far? Affordable 2nd-Class Values for Fun and (Co-)Effect." OOPSLA 2016. [doi:10.1145/2983990.2984009](https://doi.org/10.1145/2983990.2984009)
- [Pearce 2021] Pearce. "A Lightweight Formalism for Reference Lifetimes and Borrowing in Rust." ACM TOPLAS 43(1), 2021. [doi:10.1145/3443420](https://doi.org/10.1145/3443420)
- [Proust 2017] Proust. "ASAP: As Static As Possible Memory Management." University of Cambridge Technical Report UCAM-CL-TR-908, 2017. [doi:10.48456/tr-908](https://doi.org/10.48456/tr-908)
- [Racordon 2022] Racordon, Shabalin, Zheng, Abrahams, Saeta. "Implementation Strategies for Mutable Value Semantics." Journal of Object Technology 21(2), 2022. [doi:10.5381/jot.2022.21.2.a2](https://doi.org/10.5381/jot.2022.21.2.a2)
- [Reinking 2021] Reinking, Xie, de Moura, Leijen. "Perceus: Garbage Free Reference Counting with Reuse." PLDI 2021. [doi:10.1145/3453483.3454032](https://doi.org/10.1145/3453483.3454032)
- [Rust RFC 1066] "Safe `mem::forget`." Rust RFC 1066, 2015. [rust-lang.github.io/rfcs/1066-safe-mem-forget.html](https://rust-lang.github.io/rfcs/1066-safe-mem-forget.html)
- [Tang 2024] Tang, Hillerström, Lindley, Morris. "Soundly Handling Linearity." POPL 2024. [doi:10.1145/3632896](https://doi.org/10.1145/3632896)
- [Tofte 1997] Tofte, Talpin. "Region-Based Memory Management." Information and Computation 132(2), 1997. [doi:10.1006/inco.1996.2613](https://doi.org/10.1006/inco.1996.2613)
- [Ullrich 2019] Ullrich, de Moura. "Counting Immutable Beans: Reference Counting Optimized for Purely Functional Programming." IFL 2019. [doi:10.1145/3412932.3412935](https://doi.org/10.1145/3412932.3412935)
- [Villani 2025] Villani, Hostert, Dreyer, Jung. "Tree Borrows." PLDI 2025. [doi:10.1145/3735592](https://doi.org/10.1145/3735592)
- [Wadler 1990] Wadler. "Linear Types Can Change the World!" IFIP TC 2 Working Conference on Programming Concepts and Methods, 1990. [homepages.inf.ed.ac.uk/wadler/topics/linear-logic.html](https://homepages.inf.ed.ac.uk/wadler/topics/linear-logic.html)
- [Weiss 2019] Weiss, Gierczak, Patterson, Ahmed. "Oxide: The Essence of Rust." 2019. [arXiv:1903.00982](https://arxiv.org/abs/1903.00982)
- [Xu 2021] Xu, Chen, Sun, Zhou, Lyu. "Memory-Safety Challenge Considered Solved? An In-Depth Study with All Rust CVEs." ACM TOSEM 31(1), 2021. [doi:10.1145/3466642](https://doi.org/10.1145/3466642)

## Memory safety diagnostics [MEM-LINT-SELECTION]

The compiler resolves the heap strategy once for both linting and code generation. An explicit `--memory` takes precedence over `memory = "gc" | "arc" | "ownership"` in the enclosing manifest's `[project]` or `[package]` table. When both are absent, the target default in [MEM-BACKENDS] applies. The editor uses the package setting with the native default. A diagnostic carries the `memory-safety` tag and every strategy to which its rule applies. Only membership of the selected strategy enables the rule. Memory safety findings have a severity floor of `warn`, including under `--no-warnings`. A package can set `deny` to fail the build.

| Rule | Strategies | Default | Evidence reported |
| --- | --- | --- | --- |
| `memory-permanent-root` | gc, arc, ownership | warn | An authored extern exposes `osp_mem_immortal`, which lets its caller pin a managed allocation for the process lifetime. |
| `memory-gc-scanned-root` | gc | warn | An extern exposes allocation or resizing of a collector-scanned block. Managed objects reachable through it can remain live until the block is freed. |
| `memory-manual-retain` | arc, ownership | warn | An extern exposes `osp_retain` or `osp_retain_body`. ARC counts the extra reference. Ownership can change the transfer state or retain the object. |
| `memory-manual-share` | ownership | warn | An extern exposes `osp_ownership_share`. Its fallback keeps an ordinary allocation presented as a shareable handle. |
| `memory-manual-unique-release` | arc | deny | An extern exposes `osp_release_unique`, allowing an application to invalidate an outstanding reference. GC and ownership implement this particular hook as a no-op. |
| `memory-unbounded-growth` | gc, arc, ownership | warn | An unconditional direct recursive call carries a string parameter plus a nonempty string literal into the same parameter's next activation. |

### Evidence for retention [MEM-LINT-GROWTH]

“Object reachability does not necessarily imply usability, as an object may be obsolete and still reachable.” A permanent root can therefore retain obsolete data even under tracing GC. The extern diagnostic identifies the capability at the declaration. Only a call can actually pin an object. [Can self-healing software cope with loitering?, ESEC/FSE 2007](https://research.ibm.com/publications/can-self-healing-software-cope-with-loitering)

Bacon and Rajan describe reference counting's “inability to reclaim cyclic data structures.” Osprey already prevents cycles in ordinary managed values through immutable construction [MEM-ACYCLIC]. A recursive type declaration alone supplies no evidence of a live reference cycle. Direct access to a runtime hook is a separate FFI boundary, shared across source flavors. Checking this boundary preserves legitimate extern declarations and the compiler's internal heap operations. [Concurrent Cycle Collection in Reference Counted Systems, ECOOP 2001](https://doi.org/10.1007/3-540-45337-7_12)

For direct recursive string growth, each completed recursive step adds at least one byte to the next argument's length. After `n` such steps, the argument occupies at least its initial byte length plus `n`. This statement concerns the size of live text, independent of stack optimization or how promptly earlier copies are reclaimed. A branch that can terminate, an empty suffix, or a recursive argument that replaces the old text falls outside this rule. The ownership ledger proof target replays `retained_text_lower_bound` with zero axioms in Osprey’s GC, ARC and WASI proof kernels. Its premise is the per-step growth in byte length. CLI tests separately exercise recognition of the source syntax.

## Loop state in a record of numbers — [OPT-LOOP-RECORD-SPLIT]

A self-recursive loop often threads its state through a record: a filter's last samples, an oscillator's phase, a running total. Written plainly, each step builds a new record. The compiler removes that allocation under every memory backend when all of these hold:

- the record type has no type parameters and every field is `int`, `float` or `bool`;
- the loop is a top-level function with no type parameters that calls itself with all its arguments in position;
- a self-call passes the record parameter a constructor naming every field in declaration order, or, when the parameter's type is declared, a record update naming fields in declaration order;
- nothing inside the function binds the parameter's name again.

The function is then compiled as two: the function as written, which reads the record's fields once, and a loop that takes one parameter per field. In the loop a field read is a parameter read, a self-call passes the new field values, and any other use of the record builds it from the current values. So the record is allocated only where the loop stores it, hands it to another function or returns it. A self-call the rules above do not cover still calls the function as written.

The rewrite never changes what a program computes. It is skipped under source coverage, which counts the program as written ([`loop_records.rs`](../../../src/toolchain/crates/osprey-ast/src/loop_records.rs), [`loop_record_state.test.osp`](../../../src/osprey/tests/regressions/basics/loops/loop_record_state.test.osp), #565).

**Folds.** `foldList(xs, init, fn(acc, x) => step)` and `fold(range(a, b), init, fn(acc, i) => step)` whose step ends by building such a record are first written out as a generated top-level loop (`<function>$fold<k>`) that takes the list or range bounds, the accumulator and every captured variable as parameters. The split above then takes that loop, so an audio block folded over a filter state allocates one record per block, not one per sample. A fold over any other source, or one whose accumulator is not a record of numbers, stays a fold.

The loops this emits are verified against the IR-to-Lean interpreter: [`loop-records-ir-lean.sh`](../../../scripts/proof/loop-records-ir-lean.sh) proves, for every starting field value, that `step$split`, `bump$split` and `run$fold0$split` call `osp_alloc` in no block of their loop and on every way out of it, and return the exact fields after exactly one allocation ([IR-LEAN-EMITTED](../tooling/IrToLean.md#theorems-about-emitted-code-ir-lean-emitted)).

**Shadowed builtins.** The fold, filter and map rewrites rely on the builtins they name (`foldList`, `fold`, `range`, `filterList`, `mapList`) and on the builtins the written-out loop calls (`listGet`, `listLength`, `satAdd`). A rewrite is skipped when any of them means something else at that point: a binding inside the function, a parameter, or a top-level `fn`, `extern` or `let` of that name. A scalar builtin in a map body counts as pure only under the same rule ([`fusion_file_scope_shadow.test.osp`](../../../src/osprey/tests/regressions/basics/loops/fusion_file_scope_shadow.test.osp), [`fold_lift_file_scope_shadow.test.osp`](../../../src/osprey/tests/regressions/basics/loops/fold_lift_file_scope_shadow.test.osp)).

### A fold over a filtered list — [OPT-FOLD-FILTER-FUSION]

`foldList(filterList(xs, fn(n) => test), seed, fn(acc, x) => step)` is compiled as one pass over `xs` that runs `step` on the items `test` accepts. No list is built in between, so a fold that runs once per audio sample allocates nothing for its filter.

The filter as written runs every test before the fold runs any step; fused, tests and steps take turns. The two are the same program only when a test can do nothing but answer. The compiler therefore fuses only a test made of names, literals, field reads, comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`), `&&`, `||` and `!`, reading no mutable binding. A test that calls a function or does arithmetic stays a separate filter, as does one that reads an outer value under the name of the fold's item or accumulator, and a filtered list bound to a name is never fused. Like the record split, the rewritten program must type-check exactly as the original did, and is discarded otherwise.

### A fold over a mapped list — [OPT-FOLD-MAP-FUSION]

`foldList(mapList(xs, fn(m) => mapped), seed, fn(acc, x) => step)` is compiled as one pass over `xs` that computes `mapped` per element and feeds it directly to `step`, building no intermediate list ([`fusion.rs`](../../../src/toolchain/crates/osprey-ast/src/loop_records/fusion.rs), [`list_fusion.test.osp`](../../../src/osprey/tests/regressions/basics/loops/list_fusion.test.osp), #565).

The map body may use names, literals, field reads, comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`), `&&`, `||`, `!`, and unshadowed total scalar builtins (`satAdd`, `satSub`, `satMul`, `wrapAdd`, `wrapSub`, `wrapMul`, `bitAnd`, `bitOr`, `bitXor`, `toFloat`), reading no mutable binding and no free occurrence of the fold's accumulator name. When the map parameter shares a name with the fold parameter, the accumulator, or a free name in `step`, fusion introduces a fresh loop item parameter so outer names and differing types stay separated. Repeating fusion at each fold composes chains (`mapList(filterList(..))`, `filterList(mapList(..))`, `mapList(mapList(..))`) into one pass, and a fused fold whose step builds a record of numbers feeds directly into [OPT-LOOP-RECORD-SPLIT].

### Counting a filtered list — [OPT-FILTER-LENGTH-FUSION]

`listLength(filterList(xs, pred))` — matching `length(filterList(xs, pred))` and `isEmpty(filterList(xs, pred))` — counts matching elements directly in one pass over `xs` without allocating a filtered list ([`collections.rs`](../../../src/toolchain/crates/osprey-codegen/src/collections.rs), [`stages.rs`](../../../src/toolchain/crates/osprey-codegen/src/iter/stages.rs), [`list_fusion.test.osp`](../../../src/osprey/tests/regressions/basics/loops/list_fusion.test.osp), #565). The predicate still runs on every element of `xs` in order, so effectful, arithmetic, and named-function predicates preserve exact behavior. Local shadowing of `filterList` or binding the filtered list for reuse leaves it unfused.

### A self-call behind `||` or `&&` — [OPT-TAIL-SHORT-CIRCUIT]

`fn ok(xs, i, n) = i >= n || fine(xs, i) && ok(xs, satAdd(i, 1), n)` ends in a call of itself, but behind two operators. `a || b` means "`true` when `a`, else `b`" and `a && b` means "`b` when `a`, else `false`", so the compiler writes each one out as that `match` wherever the right-hand side ends in a self-call and the operator itself is the last thing the function does. The self-call is then a plain tail call and the function compiles to a loop: it uses no stack per step and reads its list through a cursor. Before this, such a scan was a real recursion and a three-million-item list exhausted the stack. A self-call on the left of the operator, or one whose answer is used again (`!ok(..)`), is no tail call and stays as written.

### Contiguous list spans in counted loops — [OPT-LIST-FLAT-SPAN]

A self-tail loop that advances an index by one can read each list from a single cursor when one contiguous span covers the loop's full range. The compiler checks the start, end and span before entering the loop and falls back to per-index reads when the span does not cover it.

An eligible loop building an empty scalar list can also reserve its output once, after those checks. Reservation requires a loop without an early exit and is limited to 4,194,304 elements. If the request cannot fit under the heap ceiling, the loop uses ordinary append growth. The [flat-span regression](../../../src/osprey/tests/regressions/basics/loops/fast_span_loops.test.osp) checks the results across flat lists, trie chunks, shared views, invalid bounds and early exits.
