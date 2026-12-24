# IR to Lean [IR-LEAN]

The IR to Lean framework turns the LLVM IR the compiler emitted into a Lean value, gives that value an executable meaning, and proves theorems about it. The first user is `--memory=ownership`: the theorems say the emitted code frees what it owns exactly once. The design is meant to grow to every kind of IR the compiler emits.

Status: in progress. [The plan](../../plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#proofs-about-the-compilers-output-ir-lean) lists what is built, what is measured and what is open. Nothing here is wired into the required `CI` check yet.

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
2. LLVM's own importer converts it to MLIR's LLVM dialect, and `mlir-opt` prints it in MLIR generic syntax. No code of ours parses LLVM text.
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
| Operations | `const`, `alloca`, `store`, `load`, `gep`, casts (`bitcast`, `ptrtoint`, `inttoptr`, `zext`, `sext`, `trunc`), `add`, `sub`, `mul`, `and`, `or`, `xor`, `shl`, `icmp`, `select`, `call` |
| Terminators | `ret`, `br`, `condBr`, `unreachable` |
| Types | integers, pointers, structs, arrays; sizes and field offsets follow clang's 64-bit layout |
| Runtime calls (`Ext`) | `osp_alloc`, `osp_alloc_tagged`, `osp_alloc_tagged_noinit`, `osp_ownership_free`, `osprey_list_append_of`, `osprey_list_append_take`, `osprey_list_append_take_owned`, `osprey_list_read_chunk`, `osprey_list_length` |

`Ext` in Lean and `EXTERNS` in `ir_lean/src/ops.py` name the same entry points and change together.

## Memory model [IR-LEAN-MEMORY]

Memory is a list of allocations that only grows. A pointer is an allocation number and a byte offset, so a freed allocation stays recognisable. The shape follows Lean-MLIR's `SLLVM` memory model (block identifiers, live or dead blocks, pointer as block plus offset).

- A value is a plain integer or a pointer. `ptrtoint`, `inttoptr` and `bitcast` keep the value, so a pointer boxed into an `i64` still names its allocation. `null` is `int 0`.
- Each allocation records whether it is live, whether it is on the heap, its size, its layout word, its stored words, and for a runtime-managed object its abstract contents.
- A persistent list is an abstract object: its elements, whether they are managed, and whether a derived version has taken them over.
- `osp_ownership_free` frees the allocation and then everything it owns: the words its layout mask marks ([GC-ARC-PERCEUS]), or a list's managed elements unless a newer version took them.

Every memory-safety violation is a `Fault`: use after free, double free, out of bounds, read of an unwritten word, free of a stack slot, free of an interior pointer. A run that answers a value committed none.

Stated limits:

- Words are keyed by byte offset; a load of a different width than the store at that offset is not distinguished.
- Stack slots are never freed.
- The model is stricter than the runtime: the runtime ignores a second free of a block it no longer tracks, and the model faults.

## Execution [IR-LEAN-EXEC]

`LlvmSubset/Exec.lean` runs one function block by block. It is total: fuel bounds the call depth and the block transitions of each call. Lean evaluates it inside a proof and can compile it.

Plain scalar `llvm.sdiv` uses truncating signed division. The interpreter reports `undefinedDivision` for a zero divisor or signed quotient overflow. The translator refuses `sdiv exact` because its additional poison condition is outside this model. [LLVM signed division](https://llvm.org/docs/LangRef.html#sdiv-instruction)

`LlvmSubset/Arithmetic.lean` builds large quotients one bit at a time. `truncatedQuotient_eq_tdiv` proves equivalence for every nonzero divisor, and the emitted-price replay checks that theorem in each Osprey kernel.

Memory changes only through four primitives in `LlvmSubset/Memory.lean`: `allocBlk`, `liveBlk`, `touch` and `killBlk`.

## General theorem [IR-LEAN-GENERAL]

`LlvmSubset.run_follows_ledger` in `LlvmSubset/Ledger.lean`:

> For every module, every function, every argument list and every amount of fuel: a run that starts from a state the ownership ledger accepts and answers at all took only steps the ledger accepts.

So every allocation the run reached is in a valid ledger state, live with exactly one owner or dead. The proof shows each of the four primitives is a step `OwnershipLedger.step` accepts, then carries that through every definition up to `runFn`. It uses the axioms `propext` and `Quot.sound` only.

What it does not say: it does not show that a run answers. A per-function theorem ([IR-LEAN-EMITTED]) shows that for one function, for every input. The compiler-wide statement, that every function the compiler emits answers, is open ([the memory safety plan](../../plans/safety/memory-safety-and-compile-time-ownership.md) V8). The ledger's borrow and move actions name compiler slots, which do not exist at the IR level; the IR-level view gives each live allocation one owner.

## Kernel cost [IR-LEAN-FORCE] [IR-LEAN-KERNEL-RFL]

- **[IR-LEAN-KERNEL-RFL]** The tactic `kernel_rfl` closes `a = b` with `Eq.refl a` and leaves the check to Lean's kernel. Lean's elaborator does not finish its own check on a symbolic run. A false statement is refused by the kernel.
- **[IR-LEAN-FORCE]** `LlvmSubset/Force.lean` rebuilds from its constructors what a step could have changed: the register an instruction binds, a block's parameters on entry, and the state after an instruction that can reach it (`Instr.changesState`; `execInstr_computes` proves the rest only compute). Each function is proved to be the identity. Rebuilding every register and the whole state at every instruction cost Lean's kernel more than the instructions did. A register is found with `Nat.beq`, which the kernel answers in one step (`lookupReg_eq`). Osprey's kernel evaluates by substitution without sharing, so a state used twice is evaluated twice; forcing hands the next step data instead of a pending computation. Stack cells are forced. Heap payloads, list elements and integer values can be arbitrary theorem parameters and pass through unchanged.
- The state carries no proofs. An earlier version carried a ledger proof inside the state; terms grew at every step, one replay took about two minutes, and the WASM kernel trapped.

## Theorems about emitted code [IR-LEAN-EMITTED]

The checked-arithmetic gate retains the Osprey-generated definitions through `opt -O2` and translates the seven checked functions. Its `tryMulAdd` examples cover an exact result, overflow in the product even when the mathematical sum fits, and overflow in the addition at both signed bounds. The ownership ledger theorem applies to every successful interpreter run of that function. [Fixture](../../../src/osprey/examples/proof/safety/checked_arith.osp) · [Proofs](../../../src/toolchain/benchmarks/proof/tools/EmittedSafetyChecks.lean) · [Gate](../../../scripts/proof/safety-ir-lean.sh) Its `price` and `quoteCode` examples cover a declared error set: each failure is its own tagged case carrying the operands that failed, the match reaches a different arm for each, and a mutant that stores one error case under another's tag is rejected.

`src/toolchain/benchmarks/proof/tools/EmittedOwnership.lean` states theorems about `single_owner.test.osp`, for every input:

| Theorem | Statement |
| --- | --- |
| `growScalar` | `grow(xs, x)` over scalars returns the longer list, frees the old list once and leaves nothing else alive. |
| `growManaged` | The same over managed elements: the element moves into the new list and is not freed with the old one. |
| `growWhen` | On the growing path the old list is freed once; on the other path the list comes back untouched and nothing is freed. |

A statement names what a caller can see (`Seen`): the object the result points at, the live heap objects and the number freed. It names no allocation numbers, so it survives a change in how many stack slots the compiler reserves.

The loop record split gate ([OPT-LOOP-RECORD-SPLIT]) proves the emitted control flow of `step$split`, `bump$split` and `run$fold0$split`. The first two functions each have one loop. The fold has a contiguous span loop and a checked cursor fallback ([OPT-LIST-FLAT-SPAN]). The structural theorems rule out recursive and indirect calls, identify the back edges, and require the result record to be allocated on every route out of the loops without allocating inside them.

For every starting field value, zero, one and three steps of `step$split` and `bump$split` return the exact fields after one allocation. Separate fold cases cover empty input, a read past the end, single-element input and two elements through each loop. The gate also replays the ownership ledger for the emitted functions. [Fixture](../../../src/osprey/examples/proof/safety/loop_records.osp) · [Proofs](../../../src/toolchain/benchmarks/proof/tools/EmittedLoopRecords.lean) · [Gate](../../../scripts/proof/loop-records-ir-lean.sh)

## Mutations [IR-LEAN-MUTATION]

Each mutant is valid LLVM IR in the subset and must lose its theorem at Lean's kernel: `leak`, `double-free` and `early-free` against `growScalar`, and `stale-phi` against `growWhen`. `scripts/proof/ir-lean.sh` builds them from the emitted IR. The loop record split gate also rejects changes that introduce a recursive call or extra back edge, alter counters and field stores, allocate within either fold loop, or let the fallback bypass the exit allocation. Each mutation must fail its named theorems.

## Differential check [IR-LEAN-DIFFERENTIAL]

Not built. The model must be checked against the real binary on random inputs on every CI run:

- **Exact tier.** Functions whose only runtime calls are `osp_alloc*` and `osp_ownership_free`: the model and the binary agree on the return value and on every allocation (size, layout) and free, in order.
- **Boundary tier.** Functions that call container entry points: they agree on the result's contents, on which root objects are freed, and on the live-object balance at return.
- The runtime needs an allocation and free trace, armed by an environment variable, at its allocation, free and `osp_ownership_free` entry points.

## Lean-MLIR [IR-LEAN-MLIR]

[Lean-MLIR](https://github.com/opencompl/lean-mlir) is not a dependency. Checked at commit `b8c4a771`:

- Its `SLLVM` memory model has no deallocation, no calls, no branches between blocks, and stores integers only.
- Its generic syntax tree holds one block per region.
- It is pinned to Lean nightly-2025-12-01 and a Mathlib nightly; Osprey's proofs and kernel replay are pinned to Lean 4.25.0.
- Its `LeanMLIR` library does not build alone: `Dialects/LLVM/Semantics.lean` imports the outer `SSA` project.

The framework keeps Lean-MLIR's conventions (MLIR's LLVM dialect shape, block-and-offset pointers) so that a later move onto it is mechanical once it has calls, deallocation and control flow.

## Multi-target generalization [IR-LEAN-MULTITARGET]

LLVM is only one compilation target. Under [Soft-Coded Output IR](../compiler/SoftCodedIR.md#7-mandatory-output-formal-verification-gate-soft-ir-verify) (`[SOFT-IR-VERIFY]`), the `[IR-LEAN]` pipeline generalizes into a pluggable, decentralized target-verification architecture (`@osprey/target-semantics`, `[SOFT-IR-SEM-SCAFFOLD]`):

- **LLVM (`@osprey/semantics-llvm`):** Today's `mlir-translate` → `@osprey/xdsl` → `LlvmSubset` pipeline is the first concrete `TargetSemantics<T>` instance (`lift_llvm`, `LlvmSemantics`, `Conv_Llvm`), upgraded to close `[IR-LEAN-AUDIT-LEDGER]`, `[IR-LEAN-AUDIT-POISON]`, `[IR-LEAN-AUDIT-BITWISE]`, and `[IR-LEAN-AUDIT-COMPOSE]`.
- **Direct WebAssembly (`@osprey/semantics-wasm`):** Reads actual emitted `.wasm` bytes directly via `lift_wasm` into WasmCert-inspired `WasmSemantics` (`[WASM-TARGET-DIRECT-PROOF]`).
- **MLIR and GPU dialects (`@osprey/semantics-mlir`):** Reads MLIR generic syntax via `@osprey/xdsl` (or SPIR-V binary) into generic SSA-with-regions semantics ([Bhat et al. 2024]) proving host-device bit-exactness (`[GPU-FOLD]`, `[GPU-MATMUL]`, `[ARITH-DEVICE-RECOVERY]`).
- **High-level and user soft-coded targets (`@osprey/semantics-js`, `@osprey/semantics-py`, `@osprey/semantics-c`, custom packages):** Each provides `(Sem_T, lift_T, Conv_T)` built on `@osprey/target-semantics`'s shared memory, `OwnershipLedger`, exact `Int64`/`ArithFault`, and DimSum boundary combinators — all replaying every `EmissionCertificate` through Osprey's single `<5,000`-LOC proof kernel (`[SOFT-IR-GATE-MANDATORY]`).

