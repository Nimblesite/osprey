# IR to Lean [IR-LEAN]

The IR to Lean framework turns the LLVM IR the compiler emitted into a Lean value, gives that value an executable meaning, and proves theorems about it. The first user is `--memory=ownership`: [EmittedOwnership.lean](../../../src/toolchain/benchmarks/proof/tools/EmittedOwnership.lean) says that three emitted functions free what they own exactly once. The design is meant to grow to every kind of IR the compiler emits.

Status: in progress. The gates in `IR_LEAN_GATES` (`scripts/make/proof.mk`) check theorems about compiled Osprey programs, such as [EmittedSafetyChecks.lean](../../../src/toolchain/benchmarks/proof/tools/EmittedSafetyChecks.lean), and about the C runtime as clang compiles it, such as [EmittedArcRuntime.lean](../../../src/toolchain/benchmarks/proof/tools/EmittedArcRuntime.lean). All of them run in the required `CI` check. [The plan](../../plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#proofs-about-the-compilers-output-ir-lean) lists what is open.

## Pipeline [IR-LEAN-PIPELINE]

```mermaid
flowchart LR
  A[osprey --llvm --memory=ownership] --> B[mlir-translate --import-llvm]
  B --> C[mlir-opt --mlir-print-op-generic]
  C --> D["@osprey/xdsl reader"]
  D --> E[ir_lean: Lean module]
  E --> F[LlvmSubset semantics]
  F --> G[Lean kernel]
  G --> H[Osprey proof kernel: gc, arc, wasm]
```

1. The compiler writes LLVM IR for a tracked program.
2. LLVM's own importer converts it to MLIR's LLVM dialect, and `mlir-opt` prints it in MLIR generic syntax. Before that, `scripts/proof/ir-import.sh` writes out as calls the few promises the importer would drop ([IR-LEAN-POISON]); no other code of ours reads LLVM text.
3. `@osprey/xdsl` reads the generic syntax into operations, blocks and regions.
4. `ir_lean` writes each defined function as a Lean `LlvmSubset.Func`.
5. Lean checks hand-stated theorems about those functions, and Osprey's proof kernel replays them.

## Interchange format [IR-LEAN-FORMAT]

The interchange format is MLIR generic syntax, as printed by `mlir-opt --mlir-print-op-generic`. Every operation has one shape: results, a quoted name, operands, successors, properties, regions, attributes and a function type. Any MLIR tool can read it, including xDSL and Lean-MLIR.

## Reader [IR-LEAN-READER]

`src/osprey/packages/xdsl` is a Python-flavor port of the reading half of [xDSL](https://github.com/xdslproject/xdsl) (Apache-2.0 with LLVM exceptions), compared against commit `efd7a0e7`:

| Module | Ports | Notes |
| --- | --- | --- |
| `Lexer` | `xdsl/utils/mlir_lexer.py` | Same token kinds and grammars. Lexes a line at a time. |
| `Ir` | `xdsl/ir/core.py`, `xdsl/dialects/builtin.py` | Closed records. An operand is the defining value's name, not an object link. |
| `AttrParser` | `xdsl/parser/attribute_parser.py`, LLVM types from `xdsl/dialects/llvm.py` | An attribute with no record is kept as `UnregisteredAttr` text. |
| `Parser` | generic half of `xdsl/parser/core.py` | Generic form only; no custom assembly formats. |

Rules:

- **[IR-LEAN-READER-TOTAL]** Reading never guesses. A malformed module is a `Error` naming the line. An attribute or type outside the port is kept as text, and a consumer that needs its structure refuses it.
- **[IR-LEAN-READER-PURE]** The package performs no effect. Index arithmetic uses the wrapping builtins, so a caller needs no `try`.

## Translation [IR-LEAN-TRANSLATE]

`src/osprey/examples/proof/ir_lean` is the command `ir_lean <module.mlir> <Namespace> [function-prefix ...]`. It prints a Lean module that defines one `Func` per defined function, a `module`, and a `Nat` constant per function.

- Values, blocks and functions are numbered in order of first definition.
- Every defined function keeps its position, so `(.fn n)` names the same function whether or not that function translated.
- A function with an operation, extern or type outside the subset becomes the empty function `⟨[]⟩`, which faults when run. The reason is written beside it as `REFUSED`.
- A function also gets a signature name without its `$mono` number, such as `«grow(ptr,i64)»`, when only one function has that signature.
- A file that cannot be read or parsed prints one `IR-LEAN-FAILED` line, which is not Lean.

The operation table follows xDSL's LLVM dialect: operand order, the property names `elem_type`, `rawConstantIndices`, `predicate` and `callee`, and the `icmp` predicate numbering.

## Lean syntax [IR-LEAN-SYNTAX]

`src/toolchain/benchmarks/proof/tools/LlvmSubset/Syntax.lean` defines the subset in the shape of MLIR's LLVM dialect: every operand is a value, a constant is an operation, and a branch passes arguments to its target block.

| Kind | Supported |
| --- | --- |
| Integer operations | `add`, `sub`, `mul`, `sdiv`, `srem`, `udiv`, `urem`, `and`, `or`, `xor`, `shl`, `lshr`, `ashr`, `smax`, `smin`, `umax`, `umin`, `sadd.sat`, `uadd.sat`, `icmp`, and `sadd`, `ssub` and `smul` `with.overflow` with `extractvalue` |
| `f64` operations | `fcmp`, `frem` |
| Casts | `bitcast`, `ptrtoint`, `inttoptr`, `zext`, `sext`, `trunc` |
| Memory | `alloca`, `load`, `store`, `getelementptr`, `atomicrmw` (`xchg`, `add`, `sub`) |
| Control | `select`, `call` by name or through a function pointer, `ret`, `br`, `condBr`, `switch`, `unreachable` |
| Promises | `nsw`, `nuw`, `inbounds`, `samesign`, `disjoint` on `or`, `!range` ([IR-LEAN-POISON]) |
| Types | integers, `f64`, pointers, structs, arrays; sizes and field offsets follow clang's 64-bit layout |
| Runtime calls | The 29 entry points `Ext` names: allocation, reference counts and single owners, persistent lists with their builders and cursors, and strings |

`Ext` in Lean and `EXTERNS` in `ir_lean/src/ops.py` name the same entry points and change together.

## Memory model [IR-LEAN-MEMORY]

Memory is a list of allocations that only grows. A pointer is an allocation number and a byte offset, so a freed allocation stays recognisable. The shape follows Lean-MLIR's `SLLVM` memory model (block identifiers, live or dead blocks, pointer as block plus offset).

- A value is a plain integer or a pointer. `ptrtoint`, `inttoptr` and `bitcast` keep the value, so a pointer boxed into an `i64` still names its allocation. `null` is `int 0`.
- Each allocation records whether it is live, whether it is on the heap, its size, its layout word, its stored words, and for a runtime-managed object its abstract contents.
- A persistent list is an abstract object: its elements, whether they are managed, and whether a derived version has taken them over.
- `osp_ownership_free` frees the allocation and then everything it owns: the words its layout mask marks ([GC-ARC-PERCEUS]), or a list's managed elements unless a newer version took them.

Every memory-safety violation is a `Fault`: use after free, double free, out of bounds, read of an unwritten word, free of a stack slot, free of an interior pointer. A run that answers a value committed none.

Stated limits:

- A load must have the width of the store that wrote the word. Reading part of a stored word, or two stored words at once, faults, which is stricter than LLVM. Zeroed memory can be read at any width.
- Stack slots are never freed, so an address of a slot that outlives its function is not caught.
- Two allocations never have the same address. In LLVM the address just past one allocation can equal the next one's, and a new allocation can take a freed one's place, so a comparison of such addresses may answer otherwise there.
- The model is stricter than the runtime: the runtime ignores a second free of a block it no longer tracks, and the model faults.

## Execution [IR-LEAN-EXEC]

`LlvmSubset/Exec.lean` runs one function block by block. It is total: fuel bounds the call depth and the block transitions of each call. Lean evaluates it inside a proof and can compile it.

Plain scalar `llvm.sdiv` uses truncating signed division. The interpreter reports `undefinedDivision` for a zero divisor or signed quotient overflow. [LLVM signed division](https://llvm.org/docs/LangRef.html#sdiv-instruction)

`LlvmSubset/Arithmetic.lean` builds large quotients one bit at a time. `truncatedQuotient_eq_tdiv` proves equivalence for every nonzero divisor, and the emitted-price replay checks that theorem in each Osprey kernel.

Memory changes only through four primitives in `LlvmSubset/Memory.lean`: `allocBlk`, `liveBlk`, `touch` and `killBlk`.

## Broken promises [IR-LEAN-POISON]

LLVM code carries promises that the optimiser relies on: that a sum does not wrap, that an address stays in its allocation, that a loaded word lies in a range. Where one does not hold, the answer is [poison](https://llvm.org/docs/LangRef.html#poison-values), and a program that acts on poison may do anything. A model that ignores the promise proves things about a program LLVM never agreed to run.

In Lean, poison is a value, `Val.poison`. Computing it is no fault, because clang computes sums ahead of a test that then drops them. Relying on it is one: a branch, a `switch`, an address or a freed pointer that is poison stops the run with a fault, and every operation on poison answers poison. A theorem that states the answer of a run therefore also says that no broken promise decided it.

| Promise | Where the answer is poison |
| --- | --- |
| `nsw`, `nuw` on `add`, `sub`, `mul`, `shl` | the exact answer does not fit the word read signed (`nsw`) or unsigned (`nuw`) |
| `nsw`, `nuw` on `trunc` | a bit is lost |
| `inbounds` on `getelementptr` | the address, or the one it starts from, lies outside the allocation or the global |
| `samesign` on `icmp` | one operand is negative and the other is not |
| `disjoint` on `or` | both words have the same bit set |
| `!range` on a load, `range` on a function's own answer | the word lies outside the range |
| a shift | the amount is the width or more |

- **[IR-LEAN-POISON-CARRIED]** No promise is dropped without a word. The translator carries a flag into the Lean instruction or refuses the function: `exact`, `nneg` and the fast-math flags are refused. MLIR's importer drops `samesign` and the metadata on a load, so `ir-import.sh` writes those as calls first, and it stops the gate at metadata it does not know. `scripts/proof/ir-import.test.sh` tests it, and `src/osprey/packages/ir_lean/tests` tests the translator.
- **[IR-LEAN-POISON-CALLER]** What a parameter promises (`noundef`, `nonnull`, `range`) binds the caller. The model does not check it, so a theorem has to give arguments that keep it.

## General theorem [IR-LEAN-GENERAL]

`LlvmSubset.run_follows_ledger` in `LlvmSubset/Ledger.lean`:

> For every module, every function, every argument list and every amount of fuel: a run that starts from a state the ownership ledger accepts and answers at all took only steps the ledger accepts.

The log of such a run is `OwnershipLedger.Clean`: once an allocation was freed, and until its number is given out again, nothing in the run reads, writes or frees it. `nothing_after_free` in [OwnershipLedger.lean](../../../src/toolchain/benchmarks/proof/tools/OwnershipLedger.lean) shows that the accepted steps leave nothing else. `Clean` speaks of the log alone, so a reader does not need the ledger's rules to know what it says. The proof of `run_follows_ledger` shows each of the four primitives is a step `OwnershipLedger.step` accepts, then carries that through every definition up to `runFn`. Both use the axioms `propext` and `Quot.sound` only.

What it does not say: it does not show that a run answers. A run that faults, on a double free or a use after free included, satisfies it, so by itself it says nothing about one function. `LlvmSubset.answers_by_ledger` puts the two halves together: given a proof that a function's run ends with a stated result, it gives the same run and result with a clean log. `growScalar`, `growManaged` and `growWhen` ([IR-LEAN-EMITTED]) are proved through it for every input, so a fault, an early free or a second free breaks them. They are the only functions it is applied to. The compiler-wide statement, that every function the compiler emits answers, is open ([the memory safety plan](../../plans/safety/memory-safety-and-compile-time-ownership.md) V8). The IR-level view gives each live allocation one owner, so the theorem says nothing about the compiler's borrow and move rules.

## Kernel cost [IR-LEAN-FORCE] [IR-LEAN-KERNEL-RFL]

- **[IR-LEAN-KERNEL-RFL]** The tactic `kernel_rfl` closes `a = b` with `Eq.refl a` and leaves the check to Lean's kernel. Lean's elaborator does not finish its own check on a symbolic run. A false statement is refused by the kernel. `kernel_exact proof` does the same for a proof that is written out.
- **[IR-LEAN-FORCE]** `LlvmSubset/Force.lean` rebuilds from its constructors what a step could have changed: the register an instruction binds, a block's parameters on entry, and the state after an instruction that can reach it (`Instr.changesState`; `execInstr_computes` proves the rest only compute). Each function is proved to be the identity. Rebuilding every register and the whole state at every instruction cost Lean's kernel more than the instructions did. A register is found with `Nat.beq`, which the kernel answers in one step (`lookupReg`). Osprey's kernel evaluates by substitution without sharing, so a state used twice is evaluated twice; forcing hands the next step data instead of a pending computation. A store forces the value it writes and the list of cells it writes into. `roundUp` forces the offset of a struct's field, which is worked out from the field before it: unforced, a struct of seven fields cost over a minute. List elements and integer values can be arbitrary theorem parameters and pass through unchanged.
- **[IR-LEAN-LEAF]** `LlvmSubset/Leaf.lean` runs a function that calls nothing, as the runtime's decision rules do, one instruction at a time. The tactic `run_leaf` picks the rule for each instruction, and the proof supplies the answers that need an argument, such as "this shift divides by 32". Registers hold words that still name the theorem's variables, so one chain of small steps covers every input. The alternative, running the function once for each combination of flags, took Osprey's kernel over a minute for a function of 17 instructions; the chain takes one second.
- The state carries no proofs. An earlier version carried a ledger proof inside the state; terms grew at every step, one replay took about two minutes, and the WASM kernel trapped.

## Theorems about emitted code [IR-LEAN-EMITTED]

The checked-arithmetic gate retains the Osprey-generated definitions through `opt -O2` and translates the checked functions. Its `tryMulAdd` examples cover an exact result, overflow in the product even when the mathematical sum fits, and overflow in the addition at both signed bounds. [Fixture](../../../src/osprey/examples/proof/safety/checked_arith.osp) · [Proofs](../../../src/toolchain/benchmarks/proof/tools/EmittedSafetyChecks.lean) · [Gate](../../../scripts/proof/safety-ir-lean.sh) Its `price` and `quoteCode` examples cover a declared error set: each failure is its own tagged case carrying the operands that failed, the match reaches a different arm for each, and a mutant that stores one error case under another's tag is rejected.

**[IR-LEAN-STEPS]** For `try` around a single `+`, `-`, `*`, `intDiv` or `%`, the same gate proves the answer for every pair of `int` operands: the exact number, or the right fault when there is none ([Proofs](../../../src/toolchain/benchmarks/proof/tools/EmittedArithmeticExact.lean)). The kernel cannot run code on operands that are variables past the first instruction that looks at them. So the proof stops at each such instruction (`LlvmSubset/Steps.lean`), uses a lemma that says what it answers for every operand (`LlvmSubset/Operators.lean`), and lets the kernel go on. Osprey's kernel does not compute `Nat.gcd`, which every proof by `omega` needs, so these lemmas do without `omega`.

`src/toolchain/benchmarks/proof/tools/EmittedOwnership.lean` states theorems about `single_owner.test.osp`, for every input. Each says that the run ends, what the caller then sees, and that the ledger accepts every allocation, read, write and free on the way, the runtime's included ([IR-LEAN-GENERAL]):

| Theorem | Statement |
| --- | --- |
| `growScalar` | `grow(xs, x)` over scalars returns the longer list, frees the old list once and leaves nothing else alive. |
| `growManaged` | The same over managed elements: the element moves into the new list and is not freed with the old one. |
| `growWhen` | On the growing path the old list is freed once; on the other path the list comes back untouched and nothing is freed. |

A statement names what a caller can see (`Seen`): the object the result points at, the live heap objects and the number freed. It names no allocation numbers, so it survives a change in how many stack slots the compiler reserves.

Two gates do the same with functions of the C runtime, as clang compiles them:

- **[IR-LEAN-ATOMIC]** `make _test_gate_fiber-ir-lean` covers the holder count that decides when a fiber or a channel is freed. The theorems are in [`EmittedFiberLifetime.lean`](../../../src/toolchain/benchmarks/proof/tools/EmittedFiberLifetime.lean), and what they assume is in [the fiber specification](../language/0011-LightweightFibersAndConcurrency.md#fiber-lifetime-concurrency-fiber-lifetime).
- **[IR-LEAN-ARC]** `make _test_gate_arc-ir-lean` covers the reference count of `memory_arc.c` ([GC-ARC-PERCEUS]). [`EmittedArcRuntime.lean`](../../../src/toolchain/benchmarks/proof/tools/EmittedArcRuntime.lean) states what one call of `osp_retain`, `osp_retain_body`, `osp_mem_sole_owner`, `tracked_drop` or `arc_drop_hdr` does to the lock and the count, for every count the word can hold: parked (0), owned, the largest and immortal (negative). Then it calls `osp_retain` and `tracked_drop` one after another. `every_trace`: whatever its owners do, in any order, the count is the number of owners left, and the block is reclaimed exactly when the last of them lets go, once. `parked_for_good`: nothing brings that block back or reclaims it again. `immortal_for_good`: nothing changes a negative count. The lock, the table lookup and the reclaim itself are stand-ins: a counter that must balance, an answer for one block, and a count of the calls. That only owners call is assumed, and no theorem is about threads.

The loop record split gate ([OPT-LOOP-RECORD-SPLIT]) checks [EmittedLoopRecords.lean](../../../src/toolchain/benchmarks/proof/tools/EmittedLoopRecords.lean) about the emitted control flow of `step$split`, `bump$split` and `run$fold0$split`. The first two functions each have one loop. The fold has a contiguous span loop and a checked cursor fallback ([OPT-LIST-FLAT-SPAN]). The structural theorems rule out recursive and indirect calls, identify the back edges, and require the result record to be allocated on every route out of the loops without allocating inside them.

For every starting field value, zero, one and three steps of `step$split` and `bump$split` return the exact fields after one allocation. Separate fold cases cover empty input, a read past the end, single-element input and two elements through each loop. [Fixture](../../../src/osprey/examples/proof/safety/loop_records.osp) · [Proofs](../../../src/toolchain/benchmarks/proof/tools/EmittedLoopRecords.lean) · [Gate](../../../scripts/proof/loop-records-ir-lean.sh)

## Mutations [IR-LEAN-MUTATION]

Each mutant is valid LLVM IR in the subset and must lose its theorem at Lean's kernel: `leak`, `double-free` and `early-free` against `growScalar`, `managed-double-free` against `growManaged`, and `stale-phi` against `growWhen`, all in [EmittedOwnership.lean](../../../src/toolchain/benchmarks/proof/tools/EmittedOwnership.lean). `scripts/proof/ir-lean.sh` builds them from the emitted IR. It also weakens the ledger itself twice, once to accept a read and once to accept a second free of a freed allocation; `dead_refuses`, on which `nothing_after_free` rests, must fail for each. The loop record split gate also rejects changes that introduce a recursive call or extra back edge, alter counters and field stores, allocate within either fold loop, or let the fallback bypass the exit allocation. Each mutation must fail its named theorems.

## Differential check [IR-LEAN-DIFFERENTIAL]

A proof about compiled code is only as true as the semantics it runs on, and `LlvmSubset` is written by hand. So it is compared with the real thing on every CI run.

**Words and addresses, with LLVM.** `LlvmTable.lean` lists operations on boundary words and on seeded random words at 1, 8, 16, 32, 64 and 128 bits, and prints what the model answers: a word, or poison. `scripts/proof/llvm-table.sh` writes each case as a small function that asks LLVM the same question, and LLVM folds the function to "agrees" or "differs". The table covers every integer operation, cast, comparison, promise and `getelementptr` of the subset, and the `f64` operations, about 265,000 cases in all.

- A case that LLVM answers differently fails the gate and is named.
- The gate then plants 15 mistakes in the semantics, one at a time, such as a remainder that forgets the overflow case or a promise that is ignored. LLVM has to contradict each at the case named for it.
- Theorems in `LlvmTable.lean` carry the main operations from the cases to every word: `add`, `sub` and `mul` are arithmetic modulo a power of two, `sdiv` and `srem` truncate, `udiv` and `urem` divide the words read unsigned, the shifts multiply and divide, and `icmp` orders words as numbers.

**Memory and the runtime, with the runtime.** `callExt` models the C runtime by hand. `RuntimeTable.lean` prints scripts of runtime calls, loads and stores. Each step is one the model allowed, taken through `execInstr`, the function every theorem runs, and carries the model's answer, the blocks that live then, and how often each is held. `runtime_table.c` takes the same steps on the runtime that ships, built with AddressSanitizer and UndefinedBehaviorSanitizer, and stops at the first difference: a number, an address, a byte of a string, a reference count, a block that should be gone, or one left over at the end. `scripts/proof/runtime-table.sh` runs all of it twice, on the runtime that counts references and on the one with a single owner.

- The scripts are every sequence of a few moves, longer ones picked by chance from a fixed seed, and lists grown in every way there is past each length where the runtime stores them differently, up to 4,100 elements. Together they make about 610,000 calls, at least 1,000 of nearly every entry point.
- Each state also tries bad moves: a use after free, a second release, a push after the seal, a buffer too small, an index out of range. A move the model refuses is counted and left out. One it accepts joins the script. So in these scripts the model allows nothing the runtime contradicts; it may refuse what the runtime would take.
- When a list passes its elements to a new version, the runtime counts the blocks in the last chunk once more for the old one. The model leaves that out, so the generator adds those copies to the counts it expects (`handedOver` in `RuntimeScript.lean`).
- Memory nobody wrote points to a block whose count may never change, so a read of such a word shows.
- The gate then plants 22 mistakes in the model, one at a time, such as a builder that survives its seal, a second owner nobody counts, or a write cursor on a list the runtime keeps in its trie. The runtime has to contradict each in the words named for it.

What the table does not reach: an address worked out from a list's header (the model keeps the elements behind the header, the runtime somewhere else; emitted code gets such an address only from a cursor), GPU buffers and other blocks with a finalizer, which the model refuses, and more than one thread. The header in front of a constant block, which says that it never dies, is taken on trust from the block's address (`constantBlock`).

Where the model and LLVM are known to differ:

- The limits listed under [IR-LEAN-MEMORY].
- A NaN that `frem` answers is always the same one. LLVM leaves its sign and payload open, so no theorem may rest on the bits of a NaN.
- Overflow intrinsics on a single bit are refused. No compiler here emits them.

## Lean-MLIR [IR-LEAN-MLIR]

[Lean-MLIR](https://github.com/opencompl/lean-mlir) is not a dependency. Checked at commit `b8c4a771`:

- Its `SLLVM` memory model has no deallocation, no calls, no branches between blocks, and stores integers only.
- Its generic syntax tree holds one block per region.
- It is pinned to Lean nightly-2025-12-01 and a Mathlib nightly; Osprey's proofs and kernel replay are pinned to Lean 4.25.0.
- Its `LeanMLIR` library does not build alone: `Dialects/LLVM/Semantics.lean` imports the outer `SSA` project.

The framework keeps Lean-MLIR's conventions (MLIR's LLVM dialect shape, block-and-offset pointers) so that a later move onto it is mechanical once it has calls, deallocation and control flow.

## Multi-target generalization [IR-LEAN-MULTITARGET]

LLVM is only one compilation target. Under [Soft-Coded Output IR](../compiler/SoftCodedIR.md#7-mandatory-output-formal-verification-gate-soft-ir-verify) (`[SOFT-IR-VERIFY]`), the `[IR-LEAN]` pipeline generalizes into a pluggable, decentralized target-verification architecture (`@osprey/target-semantics`, `[SOFT-IR-SEM-SCAFFOLD]`):

- **LLVM (`@osprey/semantics-llvm`):** Today's `mlir-translate` → `@osprey/xdsl` → `LlvmSubset` pipeline is the first concrete `TargetSemantics<T>` instance (`lift_llvm`, `LlvmSemantics`, `Conv_Llvm`), upgraded to close `[IR-LEAN-AUDIT-LEDGER]` and `[IR-LEAN-AUDIT-COMPOSE]`.
- **Direct WebAssembly (`@osprey/semantics-wasm`):** Reads actual emitted `.wasm` bytes directly via `lift_wasm` into WasmCert-inspired `WasmSemantics` (`[WASM-TARGET-DIRECT-PROOF]`).
- **MLIR and GPU dialects (`@osprey/semantics-mlir`):** Reads MLIR generic syntax via `@osprey/xdsl` (or SPIR-V binary) into generic SSA-with-regions semantics ([Bhat et al. 2024]) proving host-device bit-exactness (`[GPU-FOLD]`, `[GPU-MATMUL]`, `[ARITH-DEVICE-RECOVERY]`).
- **High-level and user soft-coded targets (`@osprey/semantics-js`, `@osprey/semantics-py`, `@osprey/semantics-c`, custom packages):** Each provides `(Sem_T, lift_T, Conv_T)` built on `@osprey/target-semantics`'s shared memory, `OwnershipLedger`, exact `Int64`/`ArithFault`, and DimSum boundary combinators — all replaying every `EmissionCertificate` through Osprey's single `<5,000`-LOC proof kernel (`[SOFT-IR-GATE-MANDATORY]`).

