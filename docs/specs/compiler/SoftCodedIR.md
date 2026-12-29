🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Soft-Coded Output IR and Verified Multi-Target Comptime Emission [SOFT-IR]

**Status:** **Normative specification; not yet implemented.** Delivery phases, prerequisites, and acceptance gates live in [the soft-coded IR and verified emitters plan](../../plans/targets/soft-coded-ir-and-verified-emitters.md) (`[SOFT-IR-PLAN]`). This specification defines required behavior; it does not claim implementation.

This contract unifies and extends [Compile-time Metaprogramming (`[META]`)](../language/0056-Metaprogramming.md), [Expansion Engine (`[EXPAND]`)](ExpansionEngine.md), [Targets (`[TARGET]`)](Targets.md), [Algebraic Effects (`[STAGE]`)](../language/0017-AlgebraicEffects.md), [Proof Kernel and Lean Bridge (`[PROOF-KERNEL]`)](../language/0055-ProofKernelAndLeanBridge.md), [Contracts and Verified Code (`[VERIFY]`)](../language/0058-ContractsAndVerifiedCode.md), [Certified Datalog Fact Layer (`[VERIFY-DATALOG]`)](../language/0059-CertifiedDatalogFacts.md), [IR to Lean (`[IR-LEAN]`)](../tooling/IrToLean.md), [Formal Verification Coverage (`[PROOF-COVERAGE]`)](../tooling/ProofCoverage.md), and [Macro Tooling (`[LSP-MACRO]`)](../tooling/MacroTooling.md).

---

## 1. Vision and Breakthrough Architecture `[SOFT-IR-AIM]`

### 1.1 The Unified Comptime Compiler Thesis `[SOFT-IR-UNIFIED]`

Traditional compilers hard-wire a rigid boundary between front-end metaprogramming (macros, templates, `comptime`) and a closed, imperative back-end code generator (typically a single hardcoded LLVM emitter). Users can generate source syntax, yet cannot specify, extend, specialize, or formally verify the intermediate representations and target outputs the compiler emits. Conversely, extensible compiler frameworks (such as MLIR or Nanopass) live outside the source language's type system, effect system, and formal verification kernel, while verified compilers (such as CompCert or CakeML) prove semantic preservation only for a fixed, closed pipeline targeting a small fixed set of machine ISAs.

Osprey collapses all three into **one multi-stage, effect-driven, proof-carrying comptime macro machine**:

1. **The entire compiler is staged compile-time computation.** Front-end expansion (Level 1a: Syntax → Canonical AST), semantic elaboration (Level 1b: Canonical AST → Typed Lowered `CoreIR`), and target emission (Level 1c: `CoreIR` → Target Output IR / Artifacts) execute over **one shared metaprogramming kernel** (`[META-KERNEL]`, `[EXPAND]`) with one phase discipline, one deterministic sandbox, one content-addressed dependency cache, and one origin-tracking chain.
2. **LLVM is strictly one target among equals (`[SOFT-IR-MULTITARGET]`).** No target IR, calling convention, memory layout, or hardware model is privileged in Osprey's core. LLVM IR, direct WebAssembly (`wasm32-direct`), MLIR and GPU shader dialects (SPIR-V, WGSL, Metal MSL), JavaScript, Python, Dart, UB-free C, direct native ISAs (ARM64, x86-64, RISC-V), and user-defined domain targets (eBPF, SQL/DBSP plans, DSP graphs, hardware netlists) are all **soft-coded targets** implementing one uniform contract.
3. **Compiler-level target specification and fine-grained lowering hooks are the same construct.** Code emission is modeled as a compile-time algebraic effect, `static effect Emit<T>`, over a typed tagless-final algebra of `CoreIR` constructs (`CoreIrAlgebra<T>`):
   - **Compiler-level soft-coding (`[SOFT-IR-COMPILER]`):** Installing a **total** static handler for `Emit<T>` defines or replaces an entire target backend for all constructs across the whole compilation — written in ordinary level-1 Osprey (or a sandboxed external worker), with zero fork of the Rust compiler crates.
   - **Hook-level soft-coding (`[SOFT-IR-HOOK]`):** Installing a **partial** static handler for `Emit<T>` — scoped to a single expression, block, loop, GPU kernel, function, type, or `CoreIR` operation pattern — intercepts code emission with full resolved **type, memory layout, effect row, ownership/Perceus reuse, and kernel-proved contract information (`LowerContext`)**, while automatically delegating every unhandled node to the outer target emitter via standard algebraic effect forwarding (`[META-EFFECTS-LOCAL-DOUBLE]`).
4. **Formal verification on the output, or it didn't happen (`[SOFT-IR-GATE]`).** Soft-coding output IR never weakens Osprey's soundness invariants (`[VERIFY-KERNEL-ONLY]`, `[PROOF-COVERAGE-RATCHET]`). Every emitted target artifact from a soft-coded compiler-level emitter or a safe-mode lowering hook **MUST** pass the **Mandatory Output Verification Gate**: the actual emitted output bytes are deterministically lifted into the target's formal operational semantics (`Sem_T`), and semantic refinement (`Target ⊑ CoreIR`) plus ownership-ledger safety (`OwnershipLedger`) are certified by Osprey's `<5,000`-LOC trusted proof kernel into a tamper-evident `EmissionCertificate`. **No valid kernel certificate means a hard compile error and zero emitted artifact.**

```mermaid
flowchart TD
    Src["Source (Default / ML / Python / TypeScript / Dart)"] --> CST["Flavor CST -> Canonical AST (ast.td)"]
    CST --> L1A["Level 1a: Front-End Expansion (META: eval, Code<T!E>, templates, macros, providers)"]
    L1A --> Check["Level 1b: HM + Pluggable Disciplines (0050/0058/0059) + Ownership (0018)"]
    Check --> CoreIR["Typed Lowered CoreIR (core_ir.td) + LowerContext + Kernel-Checked VerifiedFacts"]
    CoreIR --> L1C["Level 1c: Soft-Coded Comptime Emission (static effect Emit<T> + LowerReflect)"]
    Hooks["Scoped Lowering Hooks (partial static Emit<T> handlers w/ Type/Effect/Ownership/Proofs)"] -.->|"innermost handler override"| L1C
    Nanopass["Composable Nanopass Dialects (stacked static handlers)"] -.->|"progressive lowering"| L1C
    Total["Compiler-Level Target Emitter (total static Emit<T> handler or worker)"] --> L1C

    L1C --> OutLLVM["LLVM IR (@osprey/target-llvm)"]
    L1C --> OutWasm["Direct Wasm (@osprey/target-wasm)"]
    L1C --> OutGPU["MLIR / SPIR-V / WGSL / MSL"]
    L1C --> OutHigh["JS / Python / Dart / UB-free C"]
    L1C --> OutUser["User Soft-Coded Targets (RISC-V, eBPF, DSLs)"]

    OutLLVM --> Lift["Mandatory Output Verification Gate: Deterministic Lifter lift_T (actual bytes)"]
    OutWasm --> Lift
    OutGPU --> Lift
    OutHigh --> Lift
    OutUser --> Lift

    Lift --> Falsify["Fast Pre-Proof Falsifier (<=50ms @osprey/prop differential Sem_CoreIR vs Sem_T)"]
    Falsify -->|"Divergence / Ledger Fault"| Fail["HARD COMPILE ERROR: Zero Output Written + Shrunk Counterexample"]
    Falsify -->|"No Quick Counterexample"| Ladder["Proof-Carrying Verification Ladder (Tier V1 Universal / Tier V2 Certifying TV / Tier V3 @proof)"]
    Ladder -->|"Proof Term / Reconstructed Cert"| Kernel["Osprey Proof Kernel (<5,000 LOC, de Bruijn Criterion)"]
    Ladder -->|"Unreconstructed / Timeout / Missing"| Fail
    Kernel -->|"Rejected"| Fail
    Kernel -->|"Accepted"| Cert["EmissionCertificate + trusted.json + emitted IR score ratchet"]
    Cert --> Ship["Verified Target Artifact Emitted"]
```

---

## 2. Hard Invariants `[SOFT-IR-INVARIANTS]`

These invariants are normative and non-negotiable. Any emitter, hook, pass, or toolchain change that weakens one is a build-blocking defect.

- **`[SOFT-IR-INV-ONE-CORE]` Single canonical lowered representation.** All flavors, type disciplines, and front-end macros converge on one target-neutral, structured, SSA-typed `CoreIR` declared in `src/toolchain/schemas/core_ir.td`. `CoreIR` MUST NOT contain target-specific opcodes (no LLVM intrinsics, Wasm opcodes, or JS syntax) and MUST NOT be altered to accommodate a surface flavor (`AGENTS.md`, `[FLAVOR-BOUNDARY]`).
- **`[SOFT-IR-INV-ZERO-PRIVILEGE]` Zero privileged backend in compiler crates.** Shipped emitters (`@osprey/target-llvm`, `@osprey/target-wasm`, `@osprey/target-mlir`, etc.) implement the exact same `CoreIrAlgebra<T>`, `LowerReflect`, `TargetSemantics<T>`, and `EmissionCertificate` contracts as user-authored target packages. Anything a shipped emitter can query or emit MUST be available through the same contract to user packages.
- **`[SOFT-IR-INV-ZERO-RESIDUE]` Zero compile-time residue.** Following two-level type theory ([Kovács 2022]) and `[STAGE-RESIDUE]` / `[META-TEMPLATE-GONE]`, every `Emit<T>` handler, `LowerReflect` query, lowering hook, and `VerifiedFacts` descriptor exists strictly at Level 1. Zero metaprogramming closures, dispatch tags, or reflection tables survive into the emitted target artifact.
- **`[SOFT-IR-INV-DEBRUIJN]` Mandatory de Bruijn kernel gate (`[VERIFY-KERNEL-ONLY]`).** Only Osprey's `<5,000`-LOC trusted proof kernel (`[PROOF-KERNEL]`) may issue an accepting verdict for an `EmissionCertificate`. SMT solvers (Z3, cvc5, Alive2-style checkers), certifying e-graphs, symbolic execution engines, external workers, and AI proof proposers are strictly untrusted *proof producers*. An unreconstructed `unsat` verdict is NEVER accepted.
- **`[SOFT-IR-INV-LIFT-REAL]` Verify the emitted bytes, never the emitter's claims (`[PROOF-ORACLE-COMPILER]`).** The verification gate MUST parse the actual emitted target IR/binary artifact via `lift_T` before checking semantic refinement. An emitter cannot self-certify by returning a benign AST while writing different bytes. Every reachable instruction in every emitted unit MUST be translated by `lift_T`; any unrecognized opcode or dropped attribute on a reachable path immediately fails certification (`[PROOF-COVERAGE-EMITTER-COMPLETE]`).
- **`[SOFT-IR-INV-PURE-DET]` Pure, deterministic, bounded, panic-free emission.** Every compiler-level emitter and lowering hook runs under `[META-KERNEL-PURE]`, `[META-KERNEL-EXPLICIT]`, and `[TARGET-EMIT-DETERMINISTIC]`: bounded steps and memory, no ambient host authority (no clock, network, environment variables, or undeclared files), byte-identical output and certificates across hosts, and typed `Result` errors with zero panics (`[FAILURE-EXPLICIT]`).
- **`[SOFT-IR-INV-NO-HARM]` Zero harm to ordinary programs (`[META-NO-HARM]`).** A program using a shipped target with no custom target overrides or lowering hooks compiles to byte-identical output and diagnostics with zero additional compile-time overhead beyond checking that no user hooks apply.
- **`[SOFT-IR-INV-NO-SILENT-UNVERIFIED]` No silent unverified emission.** In default builds and under `--verify-output=strict`, emitting any unit without a kernel-checked `EmissionCertificate` is a hard compile error (`[COMPILER-RED-FAILS]`), and zero artifact is written to disk. Unverified bring-up targets or raw unsafe hooks require explicit opt-in flags (`--unsafe` / `--allow-unverified-target=<name>`), are unconditionally refused under `--sandbox` and in CI release gates, emit a mandatory loud warning on every build, are stamped in `trusted.json`, and count as `0%` verified in `ProofCoverage`.
- **`[SOFT-IR-INV-FLAVOR-UNIFORM]` Multi-flavor uniformity.** Emitters and hooks consume canonical `CoreIR` and may be written in any Osprey flavor (Default, ML, Python, TypeScript, Dart). A lowering hook applies identically regardless of which flavor authored the source module being lowered.

---

## 3. Scholarly Foundations and Comparative Breakthrough `[SOFT-IR-FOUNDATIONS]`

Every architectural mechanism in `[SOFT-IR]` synthesizes proven results from three historically siloed subfields of programming language research.

### 3.1 Multi-Stage Programming, Partial Evaluation, and Tagless-Final Compilation `[SOFT-IR-FOUNDATIONS-MSP]`

1. **Compilation as Staged Specialization (Futamura Projections):** [Futamura 1999] established that specializing an interpreter over a static program produces a compiled target program (First Projection), and specializing a specializer produces a compiler (Second Projection). Osprey's Level-1c `Emit<T>` handlers directly realize typed, multi-target staged specialization over `CoreIR`.
2. **Typed Tagless-Final Algebras:** [Carette, Kiselyov and Shan 2009] proved that representing an object language as an extensible algebra of typed combinators (rather than a closed untyped AST) allows multiple type-preserving interpretations — evaluation, partial evaluation, CPS conversion, and multi-target code generation — to coexist and extend without breaking existing terms. Osprey's `CoreIrAlgebra<T>` adapts this directly to `CoreIR` lowering: each target `T` is a typed interpretation of `CoreIR`, and each scoped hook refines selected algebra operations.
3. **Lightweight Modular Staging (LMS) and Two-Level Type Theory:** [Rompf and Odersky 2010] demonstrated that separating static (compile-time) and dynamic (run-time) types (`Rep[T]`) turns ordinary functional libraries into high-performance multi-target code generators (C, Scala, CUDA, SQL). [Taha and Sheard 2000], [Davies and Pfenning 2001], [Kameyama, Kiselyov and Shan 2011], [Kiselyov 2014], [Stucki, Biboudis and Odersky 2018], [Xie et al. 2022], and [Kovács 2022] proved how to enforce phase separation, effect safety, scope-extrusion freedom, and guaranteed zero-residue erasure of the compile-time stage.

### 3.2 Macros-as-Compilers, Nanopass Lowering, and Typed Elaboration `[SOFT-IR-FOUNDATIONS-MACROS]`

1. **Macros as Whole-Compiler Passes:** [Chang, Knauth and Greenman 2017] (*Turnstile*) and [Chang, Ballantyne, Turner and Bowman 2020] (*Turnstile+*) proved that hygienic macro systems can express complete typed languages, bidirectional type checkers, and elaborating compilers through linguistic reuse. [Christiansen and Brady 2016] (*Idris Elaborator Reflection*) and [Ullrich and de Moura 2020; de Moura and Ullrich 2021] (*Lean 4 `MetaM`*) demonstrated that exposing compiler elaboration services as a typed compile-time effect/monad lets users implement arbitrary compile-time analyses and elaborators inside the language itself without touching the trusted kernel.
2. **Nanopass Compilers and Multi-Level Dialects:** [Keep and Dybvig 2013] showed that structuring a commercial compiler as many small, single-responsibility typed passes dramatically reduces complexity while improving generated code quality. [Lattner et al. 2021] (*MLIR*) generalized this to extensible SSA-with-regions dialects supporting progressive multi-target lowering (CPUs, GPUs, accelerators). Osprey combines Nanopass + MLIR progressive lowering with algebraic effect handlers: every lowering pass is a composable static handler over structured SSA regions, reusing `@osprey/xdsl`'s MLIR generic interchange (`[IR-LEAN-FORMAT]`).
3. **Scope-Set Hygiene Across Target Boundaries:** [Flatt 2016] (*Binding as Sets of Scopes*) governs not only Osprey AST hygiene (`[META-KERNEL-HYGIENE]`) but also target-level hygienic quasiquotation (`[SOFT-IR-TYPED-OUTPUT]`): SSA registers, basic-block labels, and local symbols introduced by a target quasiquote carry fresh target-scope tags so spliced `CoreIR` operands can never accidentally shadow or capture a hook's internal temporaries.

### 3.3 Verified Multi-Target Compilation, Compositional Refinement, and Proof-Carrying Output `[SOFT-IR-FOUNDATIONS-VERIFY]`

1. **End-to-End Verified Compilation:** [Leroy 2009] (*CompCert*) and [Kumar, Myreen, Norrish and Owens 2014; Tan et al. 2019] (*CakeML*) proved that whole-program compiler correctness is stated as **behavioral refinement** (`Target ⊑ Source` on observable event traces) established via forward simulations over deterministic target semantics.
2. **Decentralized Multi-Target & Compositional Linking (The Key to Safe Verified Hooks):** Classic whole-program compiler proofs break the moment a user hooks one function with custom IR or links across heterogeneous targets (e.g., host LLVM + GPU SPIR-V + Wasm). [Patterson and Ahmed 2019] (*The Next 700 Compiler Correctness Theorems*) classified compositional compiler correctness across mixed compilation paths. [Koenig and Shao 2021] (*CompCertO*) introduced **simulation conventions** (`Conv : I_S ⇔ I_T`) to relate open component interfaces and calling conventions compositionally. [Sammler et al. 2023] (*DimSum*, POPL 2023) achieved **decentralized multi-language semantics and verification**: each target language defines its operational semantics independently as an event-communicating module, and language-agnostic combinators and wrappers link and refine components across heterogeneous memory models and target languages without fixing a global multi-language up front. Osprey adopts DimSum + CompCertO directly: proving `Refines_T(u_core, u_hook)` against `Conv_T` for a single hooked unit mathematically guarantees safe horizontal linking with every standard-compiled unit in the program!
3. **Proof-Carrying Code and Language-Parametric Translation Validation:** [Necula 1997] (*Proof-Carrying Code*) shifted trust from an arbitrarily complex code producer to a tiny, independent proof checker. [Pnueli, Siegel and Singerman 1998] and [Necula 2000] introduced **translation validation** — proving semantic equivalence for each specific compiled unit rather than proving the entire compiler once and for all. [Kasampalis, Park, Lin, Adve and Roșu 2021] (*Keq*) formalized **language-parametric cut-bisimulation**, proving cross-language translation equivalence between heterogeneous IRs using compiler-emitted synchronization cut-points.
4. **Target-Specific Formal Semantics and Certifying Automation:**
   - **LLVM IR:** [Zhao, Nagarakatte, Martin and Zdancewic 2012] (*Vellvm*) and [Zakowski et al. 2021] (ITrees-based modular executable LLVM semantics) plus [Lopes et al. 2021] (*Alive2*) established exact formal models of LLVM memory, `undef`, and `poison` refinement.
   - **WebAssembly:** [Watt 2018] and [Watt et al. 2021] (*WasmCert-Coq / WasmCert-Isabelle*) mechanized WebAssembly's complete static validation, structured control flow, and execution semantics.
   - **Generic SSA / MLIR Dialects:** [Bhat, Keizer, Hughes, Goens and Grosser 2024] (*Lean-MLIR*, ITP 2024) mechanized a generic Lean 4 calculus for SSA IRs with nested regions and verified peephole rewrites across LLVM bitvectors, structured control flow, and domain dialects — directly informing Osprey's multi-dialect Lean verification substrate.
   - **Certifying Rewrites & SMT Proof Reconstruction:** [Flatt, Coward, Willsey, Tatlock and Panchekha 2022] introduced `O(n log n)` proof-producing e-graph congruence closure for certifying algebraic optimizations, while LRAT bitvector proofs ([Cruz-Filipe et al. 2017]) and Alethe/Carcara/`lean-smt` reconstruction ([Schurr et al. 2021]; [Andreotti et al. 2023]; [Mohamed et al. 2025]) discharge SMT refinement obligations directly into Osprey's `<5,000`-LOC kernel.

### 3.4 Comparative Breakthrough Matrix `[SOFT-IR-COMPARE]`

| Capability Axis | Zig `comptime` | Rust Proc-Macros | Lean 4 `MetaM` | Racket `#lang` + Nanopass | LMS / MetaOCaml | MLIR / xDSL | CompCert / CakeML | **Osprey `[SOFT-IR]`** |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Typed AST + Effect + Ownership Info in Hooks** | Partial (types only, no effect/ownership) | No (untyped `TokenStream`) | Types & `MetaM` (no ownership/IR hooks) | Syntax props (no ownership/effects) | Staged `Rep[T]` (no ownership/effects) | IR dialects only (outside source lang) | Fixed closed compiler | **Full `LowerContext`: HM types, layouts, effects, ownership/Perceus, kernel-proved facts** |
| **Compiler-Level User-Specified Output IR** | No (fixed LLVM/self-hosted) | No (fixed rustc/LLVM) | No (fixed C/LLVM) | Yes (custom backends) | Yes (tagless/LMS generators) | Yes (C++/Python dialect passes) | No (fixed ISA targets) | **Yes: total `static handler Emit<T>` in level-1 Osprey or sandboxed worker** |
| **Scoped Lowering Hooks (Expr / Fn / Type / Op)** | Inline asm only (unverified) | No | No | Custom compiler only | Via staged DSL ops | Dialect rewrite passes | No | **Yes: partial `static handler Emit<T>` delegating unhandled ops automatically** |
| **True Multi-Target Heterogeneity** | Native + Wasm (LLVM-centric) | LLVM-centric (Cranelift WIP) | C + LLVM | Scheme/Chez/JS | C / Scala / CUDA | CPU / GPU / FPGA dialects | Fixed CPU ISAs | **Equal peers: LLVM, Direct Wasm, MLIR/GPU (SPIR-V/WGSL/MSL), JS, Py, Dart, C, Native ISAs, User DSLs** |
| **Composable Nanopass Lowering** | No | No | Elaboration only | Yes | Partial | Yes | Fixed pass list | **Yes: stacked static effect handlers with compositional proof chaining** |
| **Safe-Mode Hooks (No `--unsafe` Required)** | No (`asm` unsafe) | No (arbitrary host I/O) | Kernel-checked elaboration only | No formal IR safety | Type safety only (no memory/UB proof) | Syntactic verifiers only | No user hooks | **Yes: verified hooks run in safe mode & `--sandbox` via `EmissionCertificate`** |
| **Mandatory Output Formal Verification** | None | None | Source proofs only (compiler unverified) | None | None | External research tools only | Fixed closed compiler only | **Mandatory gate: `lift_T` on actual emitted bytes + DimSum/CompCertO refinement in `<5k`-LOC kernel** |
| **Source Contracts → Back-End Codegen Link** | None | None | Erased before C codegen | None | None | None | None | **Kernel-checked `VerifiedFacts` (`0058`/`0059`) flow into `LowerContext` & refinement premises** |
| **Sandboxed, Cached, Incremental LSP Tooling** | Partial | No (unsandboxed) | Yes (elaboration) | Yes (DrRacket stepper) | No | CLI tools only | CLI only | **Shared `[EXPAND]` cache, `osprey expand --ir`, live `CoreIR ↔ Target` LSP stepper & cert badges** |

---

## 4. The Typed Lowered Core IR (`CoreIR`) and `LowerContext` `[SOFT-IR-CORE]`

`CoreIR` is the exact, versioned, target-neutral realization of `[TARGET-LOWERED]` (`Targets.md`) elevated into the single semantic pivot between front-end elaboration and multi-target soft-coded emission.

### 4.1 Schema Authority `[SOFT-IR-CORE-SCHEMA]`

`CoreIR`, `LowerContext`, and `VerifiedFacts` are declared in one `typeDiagram` schema, `src/toolchain/schemas/core_ir.td`. `make models` generates the Rust structures, Osprey level-1 library definitions (`@osprey/core-ir`), `tdbin`/JSON worker codecs, and Lean inductive definitions (`CoreIrSyntax.lean`) from that single file; any divergence fails CI (`[TARGET-STAGES-MODELS]`).

Indicative canonical shape (exact field inventory finalized in Phase S0 of `[SOFT-IR-PLAN]`):

```typeDiagram
typeDiagram

# Monomorphized, target-neutral lowered IR [SOFT-IR-CORE-SCHEMA]
alias ValueId = Int
alias BlockId = Int
alias UnitId = String
alias Digest = String

union ScalarKind {
    Bool {} Int8 {} UInt8 {} Int16 {} UInt16 {} Int32 {} UInt32 {} Int64 {} UInt64 {}
    Float16 {} Float32 {} Float64 {}
}

union CoreType {
    Unit {}
    Never {}
    Scalar { kind: ScalarKind }
    String {}
    Pointer { pointee: CoreType mutable: Bool }
    Record { name: String fields: List<FieldLayout> }
    Union { name: String tagBits: Int variants: List<VariantLayout> }
    List { elem: CoreType }
    Map { key: CoreType value: CoreType }
    GpuBuffer { elem: ScalarKind }
    Closure { params: List<CoreType> ret: CoreType effects: EffectRow env: CoreType }
    OpaqueHandle { name: String }
}

type FieldLayout { name: String ty: CoreType byteOffset: Int }
type VariantLayout { name: String tag: Int payload: List<FieldLayout> }

type AbiLayout {
    byteSize: Int
    alignment: Int
    pointerWordMask: Int   # Bitmask of managed pointer slots at target pointerBits
    passByValue: Bool
}

union StageKind { StaticDischarged {} Dynamic {} }
union MultiplicityKind { Value {} ControlOnce {} ControlAbort {} }
type EffectEntry { name: String op: String stage: StageKind mult: MultiplicityKind }
type EffectRow { entries: List<EffectEntry> mayDiverge: Bool }

union MemoryMode { Gc {} Arc {} Ownership {} }
union OwnershipState {
    Owned {}
    Borrowed { loanId: Int }
    Moved {}
    Immortal {}
    StackNonEscaping {}
}

type OwnershipNote {
    value: ValueId
    state: OwnershipState
    reuseToken: Option<Int>    # Perceus in-place reuse allocation identity
}

# Only kernel-checked facts with valid receipts may appear here [SOFT-IR-CORE-FACTS-SOUND]
union KernelFactKind {
    IntRange { value: ValueId lo: Int hi: Int }
    LinearRel { expr: String }
    ArithDischarged { opSite: Int }
    BoundsElided { container: ValueId index: ValueId }
    NonAliasing { left: ValueId right: ValueId }
    PureNonBlocking { unit: UnitId }
    ExactReassociable { opSite: Int }
    DatalogCertified { relation: String tuple: List<String> }
}

type VerifiedFact {
    id: String
    kind: KernelFactKind
    discipline: String
    kernelReceiptDigest: Digest
}

type OriginRef {
    file: String
    line: Int
    column: Int
    flavor: String
    expansionChain: List<String>
}

type CoreValue {
    id: ValueId
    ty: CoreType
    layout: AbiLayout
    ownership: OwnershipState
    origin: OriginRef
}

union CoreOpKind {
    ConstInt { bits: Int signed: Bool value: Int }
    ConstFloat { bits: Int ieeeBits: Int }
    ConstBool { value: Bool }
    ConstString { bytesUtf8Hex: String }
    CheckedArith { op: String lhs: ValueId rhs: ValueId arithDischarged: Bool }
    WrappingArith { op: String lhs: ValueId rhs: ValueId }
    SaturatingArith { op: String lhs: ValueId rhs: ValueId }
    Bitwise { op: String lhs: ValueId rhs: ValueId }
    Compare { pred: String lhs: ValueId rhs: ValueId }
    Convert { from: ScalarKind to: ScalarKind value: ValueId }
    RecordNew { tyName: String fields: List<ValueId> reuse: Option<Int> }
    RecordGet { record: ValueId fieldIndex: Int }
    UnionNew { tyName: String tag: Int payload: List<ValueId> reuse: Option<Int> }
    UnionTag { value: ValueId }
    UnionPayload { value: ValueId variantTag: Int fieldIndex: Int }
    ClosureNew { fnUnit: UnitId captures: List<ValueId> }
    CallDirect { callee: UnitId args: List<ValueId> isTail: Bool }
    CallIndirect { closure: ValueId args: List<ValueId> isTail: Bool }
    CallExtern { symbol: String args: List<ValueId> }
    Alloc { sizeBytes: Int layoutMask: Int heap: Bool }
    Retain { value: ValueId }
    Release { value: ValueId }
    OwnershipFree { value: ValueId }
    Perform { effectName: String op: String mult: MultiplicityKind args: List<ValueId> }
    Handle { effectName: String body: CoreRegion arms: List<CoreHandlerArm> finallyRegion: Option<CoreRegion> }
    Resume { continuation: ValueId value: ValueId }
    Abort { handlerId: Int value: ValueId }
    If { cond: ValueId thenRegion: CoreRegion elseRegion: CoreRegion }
    Match { scrutinee: ValueId arms: List<CoreMatchArm> }
    Loop { initArgs: List<ValueId> body: CoreRegion }
    GpuKernelLaunch { kernelUnit: UnitId kind: String buffers: List<ValueId> }
}

type CoreOp {
    siteId: Int
    results: List<CoreValue>
    kind: CoreOpKind
    effects: EffectRow
    ownershipNotes: List<OwnershipNote>
    facts: List<VerifiedFact>
    origin: OriginRef
}

type CoreMatchArm { tag: Int bindings: List<CoreValue> body: CoreRegion }
type CoreHandlerArm { op: String mult: MultiplicityKind params: List<CoreValue> body: CoreRegion }

union CoreTerminator {
    Return { value: ValueId }
    Yield { values: List<ValueId> }
    Continue { nextArgs: List<ValueId> }
    Break { values: List<ValueId> }
    Unreachable {}
}

type CoreRegion {
    params: List<CoreValue>
    ops: List<CoreOp>
    terminator: CoreTerminator
}

type UnitBoundary {
    params: List<CoreValue>
    result: CoreType
    resultLayout: AbiLayout
    effects: EffectRow
    callingConvention: String
    ledgerPre: String
    ledgerPost: String
}

type CoreUnit {
    id: UnitId
    symbol: String
    boundary: UnitBoundary
    body: CoreRegion
    memoryMode: MemoryMode
    facts: List<VerifiedFact>
    origin: OriginRef
}

type CoreProgram {
    schemaVersion: Int
    targetName: String
    pointerBits: Int
    memoryMode: MemoryMode
    units: List<CoreUnit>
    externs: List<UnitBoundary>
}
```

### 4.2 Structural, Semantic, and Fact Rules `[SOFT-IR-CORE-RULES]`

- **`[SOFT-IR-CORE-STRUCTURED]` Structured SSA with regions.** Control flow uses nested regions (`If`, `Match`, `Loop`, `Handle`) with explicit region parameters (MLIR / WebAssembly structured control-flow style, `[TARGET-LOWERED-STRUCTURED]`). Arbitrary unstructured `goto` is prohibited. Before Level 1c runs, the compiler verifies SSA dominance, region-result typing, and single-entry/single-exit unit boundaries (`[TARGET-EMIT-REGION]`).
- **`[SOFT-IR-CORE-SEMANTICS]` Single authoritative formal semantics `Sem_CoreIR`.** The operational semantics of `CoreIR` is defined **once** in Lean 4 (`src/toolchain/benchmarks/proof/tools/CoreIr/Semantics.lean`) and checked by Osprey's proof kernel:
  - Exact 64-bit and sized two's-complement integer arithmetic with explicit `ArithFault` outcomes matching [spec 0037](../language/0037-ArithmeticEffects.md) (`INT64_MIN % -1 = ok 0`, checked overflow/underflow/div-by-zero, total `wrap*`/`sat*`).
  - Exact IEEE-754 binary16/32/64 semantics matching `[FLOAT-IEEE-RESULTS]` and `[MATH-CODE-MEANING]`.
  - Byte-exact UTF-8 strings preserving embedded NULs.
  - Algebraic effect handling (`value`, `control once`, `control abort`, `finally` exact-once cleanup) matching [spec 0017](../language/0017-AlgebraicEffects.md).
  - Exact block-and-offset memory and `OwnershipLedger` transitions (alloc, borrow, move, end-borrow, retain, release, free, reuse) matching [spec 0018](../compiler/0018-MemoryManagement.md) and `[IR-LEAN-MEMORY]`.
  - Every target's semantic preservation theorem is stated against `Sem_CoreIR`; no target invents its own source semantics.
- **`[SOFT-IR-CORE-FACTS-SOUND]` Verified facts carry kernel receipts.** `VerifiedFact` entries are populated **exclusively** from kernel-checked receipts produced by pluggable type disciplines (`@osprey/bounded`, `@osprey/contracts`, `@osprey/datalog`, `@osprey/lean4`, or user disciplines under [spec 0050](../language/0050-TypeDisciplines.md)) and verified compiler passes. Unproved heuristics, hints, or guesses MUST NOT enter `VerifiedFacts`. Whenever an emitter or lowering hook queries a `VerifiedFact` via `LowerReflect`, the fact's `kernelReceiptDigest` is automatically recorded in the build cache key AND attached as an explicit verified premise to the unit's `Refines_T` proof obligation — connecting source-level `@requires`/`@ensures`/`@law` proofs (`0058`) and whole-program Datalog facts (`0059`) directly to verified back-end optimizations (such as bounds-check elision `#826`/`#827`, overflow-check elision `#831`, and Perceus in-place reuse)!

---

## 5. The Compiler as a Comptime Macro Machine: `Emit<T>` and Lowering Hooks `[SOFT-IR-MACHINE]`

### 5.1 Three-Stage Staged Continuum `[SOFT-IR-STAGES]`

Osprey's compilation pipeline is a single phased evaluation tower over the metaprogramming kernel (`[META-PHASE]`):

| Stage | Level | Input | Output | Mechanisms | Trust Gate |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **1a — Front-End Expansion** | Level 1 | Flavor CST / Canonical AST | Expanded Canonical AST | Comptime `static` eval, `Code<T ! E>`, templates, syntax/decl macros, providers (`[META]`) | Hygiene + HM/Effect/Discipline Recheck (`[META-KERNEL-RECHECK]`) |
| **1b — Elaboration & Lowering** | Compiler Core | Expanded Canonical AST | Typed `CoreIR` + `VerifiedFacts` | HM inference, pluggable disciplines (`0050`/`0058`/`0059`), ownership analysis (`0018`), closure/ADT/effect lowering | Kernel-checked discipline receipts + `CoreIR` SSA/type/boundary verifier |
| **1c — Soft-Coded Emission** | Level 1 | Typed `CoreIR` + `LowerContext` | Target Artifacts (`TargetUnit<T>`) + `OriginMap` + `ProofHints` | Compiler-level total `Emit<T>` handlers, composable nanopass handlers, scoped partial lowering hooks, external workers | **Mandatory Output Verification Gate (`[SOFT-IR-GATE]`): `lift_T` + `<5k`-LOC Proof Kernel → `EmissionCertificate`** |

### 5.2 Compile-Time Emission Effects: `Emit<T>` and `LowerReflect` `[SOFT-IR-ALGEBRA]`

Level-1c soft-coded emission extends `[META-EFFECTS-EXPANDER]` (`0056-Metaprogramming.md`) with exactly two compile-time effects:

1. **`static effect Emit<T>`** — the tagless-final lowering algebra (`CoreIrAlgebra<T>`) for target type `T`:
   - Declares one typed lowering operation per `CoreIR` construct (`emitUnit`, `emitRegion`, `emitConst`, `emitCheckedArith`, `emitWrappingArith`, `emitBitwise`, `emitCompare`, `emitConvert`, `emitRecordNew`, `emitRecordGet`, `emitUnionNew`, `emitUnionMatch`, `emitClosureNew`, `emitCall`, `emitTailCall`, `emitExternCall`, `emitAlloc`, `emitRetain`, `emitRelease`, `emitOwnershipFree`, `emitPerform`, `emitHandle`, `emitLoop`, `emitGpuKernel`, `emitBoundaryPrologue`, `emitBoundaryEpilogue`).
   - Every operation returns `Result<TargetFragment<T>, EmitDiagnostic>` — never panics (`[FAILURE-EXPLICIT]`).
   - Operations optionally attach structured `ProofHints` (cut-point maps, loop invariant hints, value-correspondence maps, or Tier V1 rule witnesses) alongside the emitted `TargetFragment<T>` so automated translation validation (`[SOFT-IR-LADDER]`) discharges cleanly without heuristic guessing.
2. **`static effect LowerReflect`** — read-only, cache-tracked semantic reflection at Level 1c:
   - `targetInfo() -> TargetInfo`: target triple, OS, arch, pointer width, endianness, SIMD capabilities, runtime archive, memory mode (`[META-TARGET-REFLECT]`).
   - `typeOf(v: ValueId) -> CoreType` and `layoutOf(ty: CoreType) -> AbiLayout`: resolved monomorphized HM type, generic arguments, byte size, alignment, field offsets, pointer mask.
   - `effectsOf(site: SiteId) -> EffectRow`: resolved effect row, stage, and multiplicity.
   - `ownershipOf(v: ValueId) -> OwnershipNote`: ownership state, active loan, Perceus reuse token, escape status.
   - `verifiedFacts(site: SiteId) -> List<VerifiedFact>`: kernel-checked facts proved at this site (ranges, linear relations, discharged `Arith`, bounds elision, purity/non-blocking, certified Datalog tuples).
   - `unitBoundary(u: UnitId) -> UnitBoundary`: calling convention, boundary types, and `OwnershipLedger` pre/post contract.
   - `originOf(site: SiteId) -> OriginRef`: source span, flavor, and macro expansion chain.
   - **Dependency Recording Rule (`[SOFT-IR-REFLECT-CACHE]`):** Every `LowerReflect` query is recorded as a fine-grained build dependency in `[EXPAND-CACHE]`. An emitter or hook that never asks for `targetInfo().os` or a specific `VerifiedFact` is not invalidated when that unrelated property changes.

### 5.3 Mode 1 — Compiler-Level Soft-Coded Target Specification `[SOFT-IR-COMPILER]`

A user or package defines an entire compiler target for **all cases across the whole program** by supplying:

1. A **total static handler** for `Emit<T>` (implementing every operation in `CoreIrAlgebra<T>`), either as a level-1 Osprey module or as a sandboxed external worker (`[TARGET-EXTERNAL-EMITTER]`, `[EXPAND-PROTOCOL]`).
2. A **Target Semantics & Verification Package** (`TargetSemantics<T>`, `[SOFT-IR-SEMANTICS-PKG]`) supplying `Sem_T`, `lift_T`, `Conv_T`, and optional Tier V1 verified rewrite rules.
3. A **Target Row** in `osprey.toml` under `[target.<name>]` naming the emitter package, semantics package, artifact kind, capabilities, supported memory modes, runtime library, and post-emission steps (`[TARGET-EXTERNAL-DATA]`, `[TARGET-PROFILE]`).

Illustrative compiler-level target definition in level-1 Osprey (provisional surface syntax; finalized per flavor in `[SOFT-IR-PLAN]`):

```osprey
// Package: @acme/target-wasm-tiny (level-1 Osprey emitter)
import static CoreIr
import static WasmIr       // Typed WebAssembly SSA/structured IR builder
import static LowerReflect

// Compiler-level total handler for Emit<WasmIr.Module> covering every CoreIR construct
pub static handler emitWasmTiny : Emit<WasmIr.Fragment> ! LowerReflect, Fresh, Diagnose {
    emitCheckedArith(site, op, lhs, rhs, discharged) => {
        let facts = perform LowerReflect.verifiedFacts(site)
        if discharged || hasArithDischarged(facts, site) {
            // Verified elision: VerifiedFacts receipt flows into Refines_Wasm premise
            Ok(WasmIr.emitUncheckedIntOp(op, lhs, rhs))
        } else {
            Ok(WasmIr.emitCheckedIntOpWithArithFault(op, lhs, rhs))
        }
    }
    emitTailCall(site, callee, args) =>
        Ok(WasmIr.returnCall(callee, args))
    // ... total coverage of every CoreIrAlgebra operation; missing arms are a compile error
}
```

And wired in `osprey.toml` without changing a single line of the Osprey compiler:

```toml
[target.wasm-tiny]
platform = { name = "WASM-Tiny", triple = "wasm32-wasip1", pointer_bits = 32 }
emitter = { package = "@acme/target-wasm-tiny", handler = "emitWasmTiny" }
semantics = { package = "@osprey/semantics-wasm", version = "1.0.0" }
artifact = "WasmModule"
memory = ["Ownership", "Arc"]
capabilities = ["files", "fibers"]
verify_output = "strict"
```

- **`[SOFT-IR-COMPILER-TOTAL]` Totality check.** A compiler-level emitter MUST handle every operation of `Emit<T>` (`[STAGE-STATIC-TOTAL]`). A missing arm or unhandled `CoreOpKind` variant is a compile error when the emitter package is checked, never a runtime panic during user compilation.
- **`[SOFT-IR-COMPILER-CLOSED]` Zero compiler forks (`[TARGET-ADD-CLOSED]`).** Adding a complete new soft-coded target touches zero files in `osprey-syntax`, `osprey-ast`, `osprey-types`, `osprey-codegen`, or `osprey-cli`.

### 5.4 Composable Nanopass Lowering Pipelines `[SOFT-IR-NANOPASS]`

Following [Keep and Dybvig 2013] and [Lattner et al. 2021], a target may compose **multiple progressive lowering passes** as a stack of compile-time static handlers:

$$\text{CoreIR} \xrightarrow{H_1} \text{Dialect}_1 \xrightarrow{H_2} \text{Dialect}_2 \xrightarrow{H_3} \text{TargetIR}_T$$

- Each nanopass $H_i$ is an ordinary level-1 static handler translating a typed dialect $D_{i-1}$ to $D_i$ (e.g., `CoreIR → osprey.linalg → mlir.scf → mlir.gpu → spirv.module`, or `CoreIR → ClightCore → LlvmIr`).
- **Vertical Proof Composition (`[SOFT-IR-NANOPASS-COMPOSE]`):** Each pass $H_i$ supplies its own refinement certificate `D_i ⊑ D_{i-1}` (via Tier V1, V2, or V3). By transitivity of DimSum/CompCertO refinement ([Koenig and Shao 2021]; [Sammler et al. 2023]), the compiler automatically composes the chain into a single end-to-end `EmissionCertificate` proving `TargetIR_T ⊑ CoreIR`, verified by Osprey's proof kernel!
- Adding a new optimization or dialect pass in the middle of a pipeline never invalidates the proofs of upstream or downstream passes.

### 5.5 Mode 2 — Scoped Lowering Hooks with Full Semantic Context `[SOFT-IR-HOOK]`

A user does not need to write an entire backend to control generated IR. A **lowering hook** is a **partial static handler** for `Emit<T>` that overrides emission for one or more constructs while forwarding everything else to the outer target emitter (`[META-EFFECTS-LOCAL-DOUBLE]`).

Four hook granularities are supported under one uniform mechanism:

1. **`[SOFT-IR-HOOK-UNIT]` Function / Unit Hook:** Attached to a named function declaration; overrides emission of that single `CoreUnit` for target `T`. The Osprey body remains the authoritative specification (`Sem_CoreIR` meaning, type/effect signature, safe fallback on other targets, and comptime evaluation body `[TARGET-HOOK-BODY]`).
2. **`[SOFT-IR-HOOK-EXPR]` Expression / Block / Loop / Kernel Hook:** Attached to a single expression, block, iterator loop, or GPU kernel; outlined as a single-entry, single-exit `CoreUnit` whose parameters are its free variables in first-use order (`[TARGET-HOOK-OUTLINE]`).
3. **`[SOFT-IR-HOOK-PATTERN]` Type- or Construct-Directed Hook (Project / Module / Region Scope):** Intercepts every `CoreOp` across a module, lexical region, or target profile matching a predicate over `(CoreOpKind, CoreType, EffectRow, OwnershipNote, VerifiedFacts, TargetInfo)` — enabling reusable, library-distributed verified lowering rules!
4. **`[SOFT-IR-HOOK-DELEGATE]` Explicit Delegation (`delegate` / unhandled arm):** Any operation a hook does not match — or explicitly delegates after inspecting `LowerReflect` — falls through cleanly to the enclosing `Emit<T>` handler.

Illustrative verified lowering hooks (safe mode — **no `--unsafe` flag required** because both pass `[SOFT-IR-GATE]`!):

```osprey
// Example A: Project-wide type- & proof-directed lowering hook for LLVM target
// Elides signed-overflow traps when @osprey/contracts or @osprey/bounded proved range safety
import static CoreIr
import static LlvmIr
import static LowerReflect

pub static hook verifiedUncheckedAdd for @osprey/target-llvm : Emit<LlvmIr.Fragment> ! LowerReflect {
    emitCheckedArith(site, op, lhs, rhs, discharged) => {
        let ty = perform LowerReflect.typeOf(lhs)
        let facts = perform LowerReflect.verifiedFacts(site)
        match (op, ty, findArithProof(facts, site)) {
            ("add", CoreType::Scalar(Int64), Some(receipt)) =>
                // Emits plain LLVM `add i64` and attaches the kernel receipt as refinement premise.
                // Mandatory Verification Gate proves `add i64` refines `CheckedArith("add")` under `receipt`!
                Ok(LlvmIr.addI64(lhs, rhs).withPremise(receipt))
            _ => delegate()
        }
    }
}

// Example B: Function-level target-specialized hook (safe mode, verified by Tier V2/V3)
// Osprey body stays the mathematical specification and runs on every other target.
@lower(target: @osprey/target-wasm, proof: "proofs/PopcountWasm.lean#popcount_refines")
fn popcount64(x: int) -> int = {
    // Portable pure Osprey reference body (compiled on LLVM/JS/Python and used by Sem_CoreIR)
    popcountLoop(x, 0, 64)
} with {
    emitUnit(unit) => {
        let param0 = unit.boundary.params[0]
        Ok(wat{ (func $popcount64 (param $x i64) (result i64) (i64.popcnt (local.get $x))) })
    }
}
```

- **`[SOFT-IR-HOOK-ORDER]` Deterministic Precedence & Ambiguity Refusal.** When multiple lowering hooks are active for target `T`:
  1. An expression/block hook beats a function hook, which beats a lexical-region hook, which beats a module hook, which beats a target-profile hook, which beats the compiler-level total emitter (innermost-handler rule, `[META-EFFECTS-LOCAL-TARGET]`).
  2. Among multiple pattern-directed hooks at the same scope, priority follows the explicit ordered list in `[target.<name>].hooks`.
  3. Two hooks at the same scope with no declared order that both match the same `CoreOp` site are a **hard compile error** naming both hooks and the site — never silent order-dependent behavior.
- **`[SOFT-IR-HOOK-ADDITIVE]` Structural Isolation.** A hook replaces only the emitted target representation of the unit or operation it intercepts. It MUST NOT mutate other units, introduce undeclared global symbols, or alter `CoreIR` semantics (`[META-KERNEL-ADDITIVE]`).

### 5.6 Three Typed Output Construction Strata `[SOFT-IR-TYPED-OUTPUT]`

Osprey forbids unchecked string concatenation as a primary IR interface. Emitters and hooks construct target output through three typed strata, all converging to a structured `TargetUnit<T>` + `OriginMap` + `ProofHints`:

1. **`[SOFT-IR-OUTPUT-BUILDERS]` Stratum 1 — Intrinsic Typed IR Builders (Recommended):** Each target package (`@osprey/target-llvm`, `@osprey/target-wasm`, `@osprey/target-mlir`, `@osprey/target-js`, `@osprey/target-c`, etc.) exports strongly typed IR constructors generated from its `typeDiagram` target schema (or MLIR-generic op builders for MLIR dialects). Well-typed builders reject malformed operand counts, invalid types, and stack/SSA arity errors statically when the emitter or hook itself is type-checked!
2. **`[SOFT-IR-OUTPUT-QUASI]` Stratum 2 — Hygienic Typed Target Quasiquotes:** Extending `[META-SYNTAX-LITERAL]` (`0056-Metaprogramming.md`), a target package may supply a delimited literal macro (`llvm{ ... }`, `wat{ ... }`, `mlir{ ... }`, `wgsl{ ... }`, `msl{ ... }`, `js{ ... }`, `c{ ... }`) that:
   - parses target syntax statically with a fixed target grammar and reports target syntax errors at exact spans inside the literal (`[LSP-MACRO-DSL]`);
   - checks spliced `CoreValue` types against the target's boundary representation (`[TARGET-EMIT-BOUNDARY]`);
   - applies **target-level scope-set hygiene** ([Flatt 2016]): every SSA register (`%tmp`), label (`bb_loop`), or local variable introduced inside the literal receives a fresh target-introduction scope, preventing accidental register/label capture across nested hooks.
3. **`[SOFT-IR-OUTPUT-WORKER]` Stratum 3 — Structured External Worker Protocol:** External emitters and hooks written in Rust, Python (xDSL), Lean, or WebAssembly communicate over `[EXPAND-PROTOCOL]` (`tdbin`/JSON) using `typeDiagram`-generated `EmitRequest` / `EmitResponse` messages carrying `CoreProgram` / `CoreUnit`, `LowerReflect` Q&A pairs (`[EXPAND-PROTOCOL-ASK]`), structured `TargetUnit<T>` output, `OriginMap`, and `ProofHints`.

---

## 6. Multi-Target Heterogeneous Architecture: LLVM Is Only One Target `[SOFT-IR-MULTITARGET]`

`CoreIR` + `Emit<T>` + `TargetSemantics<T>` treats every compilation target as a first-class peer. No target is hard-wired into `CoreIR` or into the verification kernel.

### 6.1 Target Family Matrix `[SOFT-IR-TARGET-FAMILIES]`

| Target Family | Representative Package(s) | Output Representation | Control Flow & Effects Lowering | Memory & `Int64` Fidelity | Formal Semantics (`Sem_T`) & Lifter (`lift_T`) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **LLVM Native & Cross** | `@osprey/target-llvm` (Linux, macOS, Windows, iOS, Android, Embedded, KLEE) | Typed LLVM IR / MLIR `llvm` dialect | Structured `CoreIR` → SSA CFG; one-shot stack-switch / `abort` error returns; clang/LLD steps | 64-bit LP64/LLP64 or 32-bit ILP32; GC, ARC, Ownership; checked `Int64` via intrinsics | `mlir-translate --import-llvm` → `@osprey/xdsl` → `LlvmSemantics` (extending `[IR-LEAN]` + poison/UB model) |
| **Direct WebAssembly** | `@osprey/target-wasm` (`wasm32-direct`, WASI, browser) | Typed Wasm binary (`wasm-encoder` / WAT) | Direct structured `block`/`loop`/`if` + Wasm 3.0 `return_call`; zero LLVM dependency | 32-bit linear memory; ARC & Ownership; explicit overflow checks | Binary decoder `lift_wasm` → `WasmSemantics` (WasmCert-inspired Lean model) |
| **MLIR & GPU / Shaders** | `@osprey/target-mlir`, `@osprey/target-spirv`, `@osprey/target-wgsl`, `@osprey/target-metal` | MLIR generic SSA (`linalg`/`scf`/`gpu`/`spirv`), SPIR-V binary, WGSL, MSL | Kernel extraction seam (`[GPU-KERNEL-EXTRACT]`); structured parallel loops; barrier-safe reductions | Dense `GpuBuffer<T>` scalar widths (`[GPU-BUFFER-ELEM]`); `[ARITH-DEVICE-RECOVERY]` fault word | `@osprey/xdsl` / SPIR-V binary lifter → `MlirRegionSemantics` ([Bhat et al. 2024] Lean-MLIR) proving host/device bit-exactness |
| **Managed / Dynamic Runtimes** | `@osprey/target-js`, `@osprey/target-python`, `@osprey/target-dart` | Typed ES Modules AST, Python Core AST/bytecode, Dart Core AST | Compiler-emitted state machines / CPS for `resume` & fibers (`compile-targets` plan); zero reliance on host async semantics | Exact 64-bit signed `Int64` via `BigInt`/masked wrappers (`[VERIFY-REAL-SEMANTICS]`); explicit `ArithFault` | Typed core AST lifters (`lift_js`, `lift_py`, `lift_dart`) → `JsCoreSemantics` / `PyCoreSemantics` / `DartCoreSemantics` |
| **UB-Free C & Real-Time Embedded** | `@osprey/target-c`, `@osprey/target-embedded` | Typed Clight-style strict C subset | Structured loops, explicit tail-call trampolines, Clang `nonblocking` verified real-time regions (`[TARGET-EMBEDDED-REALTIME]`) | Zero signed-overflow UB (unsigned wrapping or explicit checks); verified deferred release | Strict C AST lifter → `ClightSubsetSemantics` (CompCert Clight discipline) |
| **Direct Native ISAs** | `@osprey/target-arm64`, `@osprey/target-x64`, `@osprey/target-riscv` | Typed Machine IR / ELF / Mach-O object bytes | Direct instruction selection & register allocation nanopasses | Concrete ABI registers + stack frames + runtime calls | Object/disassembly lifter → Lean ISA subset semantics + `Keq` cut-bisimulation ([Kasampalis et al. 2021]) |
| **User Soft-Coded & Domain Targets** | `@org/target-ebpf`, `@org/target-sql`, `@org/target-dsp`, `@org/target-hdl` | User-defined typed IR / bytecode / netlist | User-defined total `Emit<T>` handler + optional nanopasses | User-defined `Conv_T` mapping `CoreIR` domain subset to target memory/registers | User-supplied `TargetSemantics<T>` built on `@osprey/target-semantics` scaffold (`[SOFT-IR-SEM-SCAFFOLD]`) |

### 6.2 Poly-Target Compilation and Cross-Target Boundary Verification `[SOFT-IR-POLYTARGET]`

A single Osprey program may lower different units to **multiple heterogeneous targets in one build** — for example, host control logic to `@osprey/target-llvm` (ARM64), compute kernels to `@osprey/target-metal` or `@osprey/target-spirv`, and browser UI modules to `@osprey/target-wasm`:

- Each target unit carries its own `EmissionCertificate` under its target's `(Sem_T, lift_T, Conv_T)`.
- At every cross-target boundary (host ↔ GPU kernel launch `[GPU-KERNEL-EXTRACT]`, host ↔ Wasm host ABI `[WASM-WEB-ABI]`), the compiler verifies a **DimSum boundary wrapper** (`Conv_{T1 ⇌ T2}`) proving that serialized buffer layouts, element widths (`[GPU-BUFFER-ELEM]`), pointer strides (`[WASM-TARGET-WIDTH]`), and fault return codes (`[GPU-KERNEL-FAILURE]`) agree across both targets' semantics ([Sammler et al. 2023]).

---

## 7. Mandatory Output Formal Verification Gate `[SOFT-IR-VERIFY]`

> **"Formal verification on the output, or it didn't happen."**

This section defines the normative verification engine that turns soft-coded multi-target metaprogramming from a soundness hazard into the most rigorously verified compilation pipeline in existence.

### 7.1 Decentralized Semantic Contract per Target `[SOFT-IR-SEMANTICS-PKG]`

Every verified target `T` declares a versioned `TargetSemantics<T>` package (checked by Osprey's proof kernel) containing four components:

1. **`TargetAst_T` and Total Lifter `lift_T : TargetBytes -> Result<TargetAst_T, LiftError>`:**
   - Deterministically parses the **actual emitted bytes** (LLVM IR via `mlir-translate` → `@osprey/xdsl`, Wasm binary via pure-Osprey/Rust decoder, MLIR generic text via `@osprey/xdsl`, SPIR-V binary decoder, JS/Python/C core parser, etc.) into the formal Lean syntax type `TargetAst_T`.
   - Total and refusal-honest (`[IR-LEAN-READER-TOTAL]`): any syntax error, unrecognized instruction, dropped poison/overflow attribute (`[IR-LEAN-POISON]`), or missing unit fails lifting with a typed `LiftError` naming the exact instruction and unit.
2. **Operational Semantics `Sem_T`:**
   - Formalized in pinned Lean 4 and checkable by Osprey's `<5,000`-LOC proof kernel (`[PROOF-KERNEL]`).
   - Models target states, memory/allocations, integer/float semantics, poison/undefined behavior (modeled strictly: any UB or poison observable at a branch, memory op, or return is a `Fault`, never silently ignored!), external runtime calls, observable I/O/effect events, and `OwnershipLedger` compliance.
3. **Simulation Convention `Conv_T : CoreBoundary ⇔ TargetBoundary` ([Koenig and Shao 2021]; [Sammler et al. 2023]):**
   - Formally specifies how every `CoreType`, `AbiLayout`, `ArithFault`, host event, and `OwnershipLedger` ownership token maps across the boundary of a unit in target `T`.
   - Directly formalizes `[TARGET-EMIT-BOUNDARY]`: the prose ABI table in target docs is superseded by one machine-checked relation `Conv_T`.
4. **Unit Refinement Judgment `Refines_T(u_core, u_target, facts)`:**
   - States that for every initial state satisfying `u_core.boundary.ledgerPre` and every kernel-verified premise in `facts`:
     1. **Behavioral Refinement (CompCert / DimSum):** Every observable execution trace (return value, `ArithFault`, effect/host event sequence, or valid divergence) of `u_target` under `Sem_T` is an allowed trace of `u_core` under `Sem_CoreIR`, related at entry and exit by `Conv_T`.
     2. **Fault & UB Freedom:** Whenever `u_core` does not fault under `Sem_CoreIR`, `u_target` NEVER hits undefined behavior, poison propagation into an observable sink, stack corruption, or target trap.
     3. **Ownership Ledger Preservation (`[IR-LEAN-GENERAL]`, `[IR-LEAN-AUDIT-LEDGER]`):** Under ARC and Ownership modes, every execution of `u_target` takes only valid `OwnershipLedger` transitions (zero use-after-free, zero double-free, zero out-of-bounds, zero interior-pointer free, zero leaked allocations on both normal return and `abort` paths).

### 7.2 Horizontal Compositionality Theorem (Why Verified Hooks Are Safe) `[SOFT-IR-COMPOSE]`

A verified lowering hook replaces the emitted code of one unit (or expression) `u_h` while standard units `u_1, ..., u_k` are emitted by the target's default emitter. Because every unit has a single entry, single exit, explicit `UnitBoundary`, and zero access to other units' internal registers or stack frames (`[TARGET-EMIT-REGION]`), **DimSum / CompCertO horizontal compositionality** yields the foundational metatheorem of `[SOFT-IR]`:

$$\frac{\forall i \in \{1..k\},\ \text{Refines}_T(u_i, \hat{u}_i, \Phi_i) \quad \wedge \quad \text{Refines}_T(u_h, \hat{u}_h^{\text{hook}}, \Phi_h)}{\text{Refines}_T\!\left(\text{link}_{\text{Core}}(u_1, \dots, u_k, u_h),\ \text{link}_T(\hat{u}_1, \dots, \hat{u}_k, \hat{u}_h^{\text{hook}}),\ \bigcup \Phi\right)}$$

**Consequences:**
- A verified lowering hook preserves **all** source-level guarantees proved in [0058-ContractsAndVerifiedCode.md](../language/0058-ContractsAndVerifiedCode.md) (`@requires`, `@ensures`, `@law`, `@invariant`, `@protocol`), memory safety (`0018`), and `[FAILURE-EXPLICIT]`.
- Verified lowering hooks therefore operate in **safe mode by default** — **no `--unsafe` flag is needed** — and remain valid under `--sandbox`!

### 7.3 The 4-Tier Proof-Carrying Verification Ladder `[SOFT-IR-LADDER]`

The compiler discharges `Refines_T(u_core, lift_T(bytes), facts)` for every emitted unit through a deterministic four-tier ladder. **Tiers V1, V2, and V3 all terminate in Osprey's `<5,000`-LOC proof kernel (`[SOFT-IR-INV-DEBRUIJN]`).**

```mermaid
flowchart TD
    Emit["Emitted Target Artifact Bytes + CoreIR Unit + VerifiedFacts + ProofHints"] --> Lift["1. lift_T(bytes) -> TargetAst_T (Total, Zero Skipped Opcodes)"]
    Lift -->|"LiftError / Unrecognized Op"| Reject["HARD COMPILE ERROR (Zero Artifact Written)"]
    Lift -->|"TargetAst_T"| Valid["2. Target Static Validator & Unit Boundary Check (Conv_T)"]
    Valid -->|"Invalid IR / ABI Mismatch"| Reject
    Valid -->|"Valid"| Fast["3. Fast Pre-Proof Differential Falsifier (<=50ms @osprey/prop)"]
    Fast -->|"Counterexample Found"| Reject
    Fast -->|"Passed"| Dispatch{"4. Verification Tier Selection"}

    Dispatch -->|"Emitter/Hook carries V1 Universal Rule"| V1["Tier V1: Instantiate Universal Soundness Theorem + Check Side-Conditions"]
    Dispatch -->|"General User Hook / Custom Emitter"| V2["Tier V2: Certifying Translation Validation (Cut-Bisimulation + E-Graph + LRAT + Alethe SMT)"]
    Dispatch -->|"Explicit @proof Certificate Attached"| V3["Tier V3: Check Structural Statement Match + Load Proof Term"]

    V1 --> Kernel["5. Osprey Proof Kernel (<5,000 LOC) Replay & Axiom Policy Check"]
    V2 -->|"Reconstructed Proof Term"| Kernel
    V2 -->|"Unreconstructed / Timeout"| Reject
    V3 --> Kernel

    Kernel -->|"Kernel Rejects / Forbidden Axiom"| Reject
    Kernel -->|"Kernel Accepts"| Cert["6. Issue EmissionCertificate -> Update trusted.json & ProofCoverage -> Write Artifact"]
```

#### Tier V1 — Verified-by-Construction Lowering Rules & Emitters (`[SOFT-IR-TIER-V1]`)
- **How it works:** A compiler-level emitter, nanopass, or reusable hook is proved **once** in Lean 4 / Osprey kernel as a universal theorem (`∀ u_core, SideCond(u_core, facts) → Refines_T(u_core, emit(u_core), facts)`), following CompCert ([Leroy 2009]), CakeML ([Tan et al. 2019]), and Lean-MLIR ([Bhat et al. 2024]).
- **Per-build work:** At compile time, the emitter outputs the rule witness sequence; the verifier checks the finite side-conditions and replays the compact instantiation proof term in Osprey's proof kernel in milliseconds.
- **Target use:** All shipped emitters (`@osprey/target-llvm`, `@osprey/target-wasm`, `@osprey/target-mlir`), standard nanopass optimizations, and high-reuse community lowering libraries.

#### Tier V2 — Automated Certifying Translation Validation (`[SOFT-IR-TIER-V2]`)
- **How it works:** For arbitrary user-authored lowering hooks or optimizing soft-coded emitters that have not been proved universally ahead of time, the compiler validates **this exact compilation instance** ([Pnueli, Siegel and Singerman 1998]; [Necula 2000]):
  1. **Fast Pre-Proof Differential Falsification (`<= 50 ms`):** Using `@osprey/prop` (`[VERIFY-FALSIFY-PREPROOF]`), runs `Sem_CoreIR(u_core)` against `Sem_T(lift_T(bytes))` on boundary-flooded inputs (`0`, `±1`, `INT64_MIN/MAX`, `±0.0`, `NaN`, `±Inf`, empty/singleton lists/records) and randomized inputs while checking `OwnershipLedger` transitions. Broken custom IR fails immediately with a minimal shrunk counterexample showing the exact input where `CoreIR` and target output diverged!
  2. **Symbolic Cut-Bisimulation & Refinement Synthesis:** Builds a synchronization cut-point graph ([Kasampalis et al. 2021]) from `CoreIR`'s structured regions and any `ProofHints` supplied by the hook (loop invariants, register maps, cut-point correspondences).
  3. **Layered Untrusted Proof Producers → Mandatory Kernel Reconstruction:** Applies Osprey's layered verification stack (`[VERIFY-PROVERS]` in `0058`):
     - Deterministic kernel evaluation (`kernel_rfl` / forced symbolic reduction `[IR-LEAN-FORCE]`) and LIA (Omega/Cooper);
     - Proof-producing e-graph congruence closure ([Flatt et al. 2022]) for algebraic rewrites, strength reduction, and instruction selection;
     - LRAT bitvector proof synthesis (`bv_decide` [Cruz-Filipe et al. 2017]) for exact two's-complement, bitwise, and SIMD lane equivalence;
     - Alive2-style SMT refinement encoding ([Lopes et al. 2021]) via `cvc5`/Z3 emitting **Alethe/Carcara** proofs ([Schurr et al. 2021]; [Andreotti et al. 2023]; [Mohamed et al. 2025]) reconstructed into Osprey kernel terms.
  4. **Strict Reconstruction Law:** If every producer times out or returns `unsat` without a kernel-reconstructed proof term, Tier V2 **FAILS** and emits a hard compile error naming the exact unproved cut-point obligation and how to supply a `ProofHint` or Tier V3 `@proof`.

#### Tier V3 — Proof-Carrying User Certificate (`[SOFT-IR-TIER-V3]`)
- **How it works:** For advanced target-specific lowering (custom SIMD vectorization, warp-level GPU shuffles, bit-manipulation intrinsics, custom ISA scheduling) beyond automated translation validation, the hook attaches an explicit proof certificate: `@proof "<file.lean>#<theorem>"`.
- **Anti-Forgery Structural Check:** The compiler synthesizes the exact required Lean goal `Refines_T(u_core, lift_T(bytes), facts)` directly from the live `CoreIR` unit and the actual lifted target bytes, verifies **structural equality** of the theorem statement via `DeclarationBodies` (`[PROOF-KERNEL-THEORY]`, never by name or pretty-printed string!), verifies the axiom set (`propext`, `Quot.sound` only for pure executable refinements), and replays the proof term in Osprey's `<5,000`-LOC proof kernel!
- Changing a single instruction in the hook or a single expression in the Osprey body immediately changes the synthesized goal and invalidates the certificate until the proof is updated.

#### Tier V4 — Quarantined Unverified Escape Hatch (`[SOFT-IR-TIER-V4]`)
- **Purpose:** Strictly reserved for early bring-up of experimental hardware targets that do not yet have a formalized `Sem_T`, or explicitly marked `unsafe` raw output hooks during low-level prototyping.
- **Hard Quarantine Rules:**
  1. **Never default.** Requires explicit CLI opt-in (`--unsafe` for raw hooks, `--allow-unverified-target=<name>` for targets lacking `TargetSemantics<T>`). No `osprey.toml` key, target profile, source pragma, environment variable, or dependency package may enable it (`[TARGET-UNSAFE-FLAG]`).
  2. **Mutually exclusive with strict verification and sandboxing.** Combining `--unsafe` or `--allow-unverified-target` with `--verify-output=strict`, `--sandbox`, the browser compiler, or CI release gates is a hard compile error.
  3. **Loud disclosure & zero proof credit.** Every build prints a mandatory warning counting every unverified unit/target, stamps `UNVERIFIED_OUTPUT_OVERRIDE` / `UNVERIFIED_TARGET` into `trusted.json`, and reports `0%` verified in `ProofCoverage` for every affected unit — never inflating the emitted IR score.

### 7.4 Mandatory Gate Policy `[SOFT-IR-GATE-MANDATORY]`

| Build Mode | CLI Flag | Soft-Coded Emitters & Hooks Allowed | Certificate Requirement | Proof Coverage Credit |
| :--- | :--- | :--- | :--- | :--- |
| **Strict Verified (Default for Verified Targets & Safe Hooks)** | *(default)* or `--verify-output=strict` | All compiler-level verified emitters & safe-mode lowering hooks | **Mandatory kernel-checked `EmissionCertificate` (Tier V1, V2, or V3) for 100% of emitted units.** Missing or failing proof → **hard compile error, zero artifact written.** | **100% of certified units count toward the emitted IR score (`[PROOF-COVERAGE-EMITTER]`).** |
| **Unverified Prototype Target** | `--allow-unverified-target=<T>` | Target `<T>` without `TargetSemantics<T>` (banned in `--sandbox` & release CI) | Lifter/validator check if present; stamped `UNVERIFIED_TARGET` in `trusted.json` + loud warning | **0% verified** (excluded from verified numerator; counted in denominator) |
| **Legacy Unsafe Raw Hooks** | `--unsafe` | `unsafe`-annotated raw hooks (`[TARGET-UNSAFE]`, banned in `--sandbox` & release CI) | Target syntax + boundary + native verifier only (`[TARGET-HOOK-CHECK]`); stamped `UNVERIFIED_OUTPUT_OVERRIDE` in `trusted.json` | **0% verified** for hooked units (`[TARGET-HOOK-RECORD]`) |

### 7.5 The `EmissionCertificate` Schema `[SOFT-IR-CERT]`

Declared in `src/toolchain/schemas/emission_cert.td` and linked from `trusted.json` (`src/toolchain/schemas/trusted.td`):

```typeDiagram
typeDiagram

alias Digest = String

union VerificationTier {
    V1UniversalRule { ruleId: String }
    V2TranslationValidation { producer: String }
    V3UserProof { theoremName: String sourceFile: String }
}

type UnitReceipt {
    unitId: String
    symbol: String
    coreIrDigest: Digest
    liftedTargetDigest: Digest
    instructionCount: Int
    hooksApplied: List<String>
    premiseFactDigests: List<Digest>
    tier: VerificationTier
    axiomsUsed: List<String>
    proofTermDigest: Digest
}

type EmissionCertificate {
    schemaVersion: Int
    targetName: String
    emitterPackage: String
    emitterDigest: Digest
    semanticsPackage: String
    semanticsDigest: Digest
    kernelDigest: Digest
    artifactDigest: Digest
    totalUnits: Int
    verifiedUnits: Int
    unitReceipts: List<UnitReceipt>
}
```

- **`[SOFT-IR-CERT-COMPLETE]` Complete-unit invariant.** A valid strict `EmissionCertificate` MUST satisfy `verifiedUnits == totalUnits`, with one `UnitReceipt` for every unit in the emitter's `[TARGET-EMIT-MAP]` and zero units omitted (`[PROOF-COVERAGE-EMITTER-COMPLETE]`).
- **`[SOFT-IR-CERT-INDEPENDENT]` Independent replay.** `osprey verify-cert <artifact> <cert.json>` replays every `UnitReceipt` against the actual artifact bytes using `lift_T` and Osprey's proof kernel (or an independent cross-checker such as `lean4lean`/`nanoda`, `[PROOF-TRUST]`), allowing CI, package registries, and downstream users to audit emitted binaries without trusting the build machine!

### 7.6 Reusable Target Semantics Scaffold `@osprey/target-semantics` `[SOFT-IR-SEM-SCAFFOLD]`

To make formally verifying a brand-new user target practical rather than a multi-year Coq dissertation, Osprey ships `@osprey/target-semantics` — a composable Lean 4 / Osprey-kernel library providing:

1. **Parametric Memory & Ownership Core:** Generalized block-and-offset memory (`LlvmSubset/Memory.lean`) parameterized by pointer width (`32` or `64`), endianness, and `OwnershipLedger` with full borrow/move/reuse tracking (`[IR-LEAN-AUDIT-LEDGER]`).
2. **Exact Numeric & Fault Library:** Reusable `Int8..Int64`, `UInt8..UInt64`, `Float16/32/64`, `ArithOutcome`, and `Poisoned<V>` value domains (`[IR-LEAN-POISON]`).
3. **DimSum Event & Wrapper Combinators:** Standardized labeled transition system interfaces, horizontal linking combinators, vertical pass-composition theorems, and cross-target ABI wrappers (`Conv_T`).
4. **Generic SSA-with-Regions Semantics:** Lean-MLIR-style generic dialect interpreter ([Bhat et al. 2024]) for any target represented in MLIR generic syntax via `@osprey/xdsl`.
5. **Cut-Bisimulation & Proof-Hint Tactics:** Reusable `Keq`-style cut-bisimulation lemmas and forced symbolic evaluation combinators (`[IR-LEAN-FORCE]`) so new targets inherit fast Osprey-kernel replay out of the box.

---

## 8. Execution Engine, Caching, Security, and Sandboxing `[SOFT-IR-ENGINE]`

### 8.1 Unified Engine Reuse `[SOFT-IR-ENGINE-REUSE]`

Level-1c soft-coded emission uses **zero separate runner infrastructure**. It runs directly on the shared engine of [ExpansionEngine.md](ExpansionEngine.md) (`[EXPAND-SHARED]`):

- **Native tier:** Shipped Rust emitters compiled against `core_ir.td`.
- **Evaluator tier:** Level-1 Osprey emitters and hooks executed by the built-in deterministic evaluator (AST interpreter or direct-emitted Wasm inside `osprey`, `[EXPAND-EVALUATOR]`), with zero clang/linker dependency at compile time!
- **Worker tier:** Persistent sandboxed external emitters/hooks (Rust, Python/xDSL, Lean, Wasm) speaking `[EXPAND-PROTOCOL]` (`tdbin`/JSON) with `EmitRequest` / `EmitResponse` messages generated from `core_ir.td`.

### 8.2 Content-Addressed Caching and Early Cutoff `[SOFT-IR-CACHE]`

Extending `[EXPAND-CACHE]` ([Mokhov, Mitchell and Peyton Jones 2018]):

- **Emission cache key (per unit):** `(CoreUnit digest, recorded LowerReflect answers, emitter package & handler content hash, ordered applied hooks content hashes, premise VerifiedFact receipt digests, protocol version)`.
- **Verification certificate cache key (per unit):** `(CoreUnit digest, lifted TargetAst_T digest, TargetSemantics<T> digest, premise VerifiedFact receipt digests, kernel digest, axiom policy)`.
- **Early cutoff (`[SOFT-IR-CACHE-CUTOFF]`):**
  - If a hook changes its internal helper logic or formatting yet emits byte-identical `TargetAst_T`, the **verification certificate cache hits immediately** — zero re-proving!
  - If an edit to an Osprey source file changes only function `f`, only `f`'s unit is re-emitted and re-certified; every untouched unit's emitted output and `EmissionCertificate` receipt are reused in `<= 20 µs`.
- All caches are shared across `osprey build`, `osprey check`, `osprey test`, `osprey verify-ir`, and the language server (`osprey-lsp`).

### 8.3 Security and Supply-Chain Rules `[SOFT-IR-SECURITY]`

- **`[SOFT-IR-SEC-SANDBOX]` Verified soft-coded emission works under `--sandbox`.** Because Level-1c emitters and hooks have zero ambient authority (only `Emit<T>`, `LowerReflect`, `Diagnose`, `Fresh`, and declared content-hashed inputs inside `[EXPAND-SANDBOX]`) AND every emitted unit is kernel-certified before emission, verified soft-coded targets and verified lowering hooks remain **permitted under `--sandbox`** and in the browser compiler (when shipped as Wasm).
- **`[SOFT-IR-SEC-MANIFEST]` Explicit manifest & lock-file authority.** Packages exporting targets, emitters, lowering hooks, or semantics declare them in `osprey.toml` (`[target-emitter]`, `[lowering-hooks]`, `[target-semantics]`). Dependency emitters and hooks are NEVER active implicitly: the root project MUST explicitly enable them in `[target.<name>]` (`[TARGET-EXTERNAL-NAMED]`, `[TARGET-HOOK-PACKAGES]`), and every worker/Wasm binary is pinned by cryptographic content hash in the lock file.
- **`[SOFT-IR-SEC-NO-INSTALL-EXEC]` Zero install-time execution.** Package invariant 4 (`[PACKAGE-THREATS]`) holds without exception: nothing in an emitter, hook, or semantics package runs during fetch, install, lock, or plan resolution.

---

## 9. Developer Experience, Diagnostics, and Tooling `[SOFT-IR-TOOLING]`

Extending [MacroTooling.md](../tooling/MacroTooling.md) (`[LSP-MACRO]`) and obeying the [error message rules](../tooling/ErrorMessages.md) (short plain-English summary naming concrete symbols + concrete remediation + optional `[AI: ...]` context at the end, uniform across all flavors):

- **`[SOFT-IR-CLI]` CLI inspection & verification commands:**
  - `osprey expand --ir --target=<T> [--unit=<fn>] [--json] <file>`: prints `CoreIR`, every applied lowering hook, the emitted target IR, origin links, and the `EmissionCertificate` tier per unit.
  - `osprey verify-ir --target=<T> [--strict] [--emit-cert <path>] <file>`: runs the full Mandatory Output Verification Gate and outputs per-unit verification receipts and `ProofCoverage` impact.
  - `osprey verify-cert <artifact> <cert.json>`: independently lifts the artifact and replays every `UnitReceipt` in Osprey's proof kernel.
- **`[SOFT-IR-LSP]` Editor & language-server integration:**
  - **Verification CodeLens & status gutter:** Every hooked function/expression displays live status (`✓ Verified (V1)`, `✓ Verified (V2: 18 ms)`, `✓ Verified (V3)`, or `✗ Refinement failed`).
  - **Side-by-side `CoreIR ↔ Target IR` live view & nanopass stepper:** Clicking a CodeLens opens a read-only virtual document showing `CoreIR`, each intermediate nanopass dialect, and the final target IR side by side — selecting any emitted target instruction highlights both the originating Osprey expression AND the exact hook/emitter line that produced it (`[SOFT-IR-CORE-SCHEMA]` `OriginRef`).
  - **Latency rule (`[LSP-MACRO-LATENCY]`):** Heavy Tier V2 SMT reconstruction runs asynchronously on the verification thread and cancels on edit; fast pre-proof falsification (`<= 50 ms`) and cached certificates answer immediately without ever blocking hover or completion.
- **`[SOFT-IR-DIAG-BLAME]` Precise blame attribution:**
  - **Refinement failure / counterexample:** Points directly at the lowering hook (or emitter arm) that produced the divergent output, shows the minimal shrunk input witness, displays `CoreIR` expected behavior vs `Target` observed behavior, and includes `[AI: unit=..., target=..., site=..., obligation=..., counterexample=...]`. Example:
    > `Lowering hook 'verifiedUncheckedAdd' for target 'llvm' broke arithmetic semantics on 'sumStep': for x = 9223372036854775807, y = 1, CoreIR faults with Arith.Overflow while emitted LLVM 'add i64' wraps to -9223372036854775808. Guard this hook with a kernel-checked 'ArithDischarged' fact or emit checked arithmetic. [AI: target=llvm unit=sumStep tier=V2 witness={x:9223372036854775807,y:1}]`
  - **Missing certificate / unreconstructed solver proof:** Names the exact unproved cut-point obligation and recommends adding a `ProofHint` or Tier V3 `@proof` certificate.
  - **Target syntax / boundary error in a hook:** Reported inside the hook's target literal or builder call, never blamed on the user's call site.
- **`[SOFT-IR-DEBUG]` Debugging, profiling, and coverage:**
  - Debug symbols (`DebugArtifacts.md`), stack traces, and CPU profiles read `OriginMap` to map target instructions through hooks back to user source spans (with the active hook named in trace metadata when stepping into a lowered unit).
  - Source test coverage counts user code only; emitter/hook coverage is measured in the emitter/hook's own package test suite (`[LSP-MACRO-DEBUG]`).

---

## 10. Relation to Existing Specifications `[SOFT-IR-RELATION]`

This specification supersedes no existing guarantee; it elevates and unifies existing contracts:

| Contract | Existing Role | How `[SOFT-IR]` Extends / Aligns With It |
| :--- | :--- | :--- |
| [0056-Metaprogramming.md](../language/0056-Metaprogramming.md) (`[META]`) | Level-1a front-end expansion (Syntax → AST), `Reflect`, static effect substitution | Extends the same phase/kernel model to Level-1c emission (`Emit<T>` + `LowerReflect`); upgrades `[META-TARGET-HOOK]` so verified lowering hooks run safely via `[SOFT-IR-GATE]`. |
| [Targets.md](Targets.md) (`[TARGET]`) | Target table, lowered program, emitter contract, external targets, `--unsafe` hooks | Realizes `[TARGET-LOWERED]` as `CoreIR` (`core_ir.td`); upgrades `[TARGET-HOOK]` to verified safe-mode lowering hooks (`[SOFT-IR-HOOK]`) while quarantining raw `--unsafe` hooks as Tier V4; upgrades `[TARGET-EXTERNAL-PROOF]` to mandatory `[SOFT-IR-GATE]`. |
| [ExpansionEngine.md](ExpansionEngine.md) (`[EXPAND]`) | Shared sandboxed evaluator/worker engine, `tdbin` protocol, cache, origins | Reused verbatim (`[EXPAND-SHARED]`) for Level-1c emitters and hooks; adds `EmitRequest`/`EmitResponse` over the same `tdbin` framing. |
| [0017-AlgebraicEffects.md](../language/0017-AlgebraicEffects.md) (`[STAGE]`) | Compile-time static handlers with zero runtime residue | `Emit<T>` and `LowerReflect` are ordinary compile-time static effects; compiler-level emitters are total static handlers and hooks are scoped partial static handlers. |
| [0058-ContractsAndVerifiedCode.md](../language/0058-ContractsAndVerifiedCode.md) (`[VERIFY]`) | Kernel-checked `@requires`/`@ensures`/`@law`, `@osprey/prop` falsification, de Bruijn kernel | Source-level proved facts flow as `VerifiedFacts` into `LowerContext`; horizontal hook composition preserves every source contract down to emitted target bytes; `@osprey/prop` drives fast pre-proof differential falsification. |
| [0059-CertifiedDatalogFacts.md](../language/0059-CertifiedDatalogFacts.md) (`[VERIFY-DATALOG]`) | Certified whole-program AST analyses | Whole-program kernel-certified facts (escape, taint, non-aliasing, call-graph acyclicity) flow into `VerifiedFacts` to enable verified lowering optimizations. |
| [IrToLean.md](../tooling/IrToLean.md) (`[IR-LEAN]`) | LLVM IR → MLIR → `@osprey/xdsl` → `LlvmSubset` Lean proofs | Becomes the first concrete target verification instance (`@osprey/semantics-llvm`) inside the generalized multi-target `(Sem_T, lift_T, Conv_T)` architecture (`[IR-LEAN-MULTITARGET]`). |
| [ProofCoverage.md](../tooling/ProofCoverage.md) (`[PROOF-COVERAGE]`) | Per-emitter emitted IR score ratchet | Verified soft-coded emitters and verified safe-mode hooks earn verified coverage credit strictly via complete `EmissionCertificate` receipts; unverified Tier V4 builds earn `0%`. |
| [MacroTooling.md](../tooling/MacroTooling.md) (`[LSP-MACRO]`) | Origin blame, expansion stepper, `osprey expand` | Extended with `osprey expand --ir --target=<T>`, `CoreIR ↔ Target` diff view, nanopass stepper, and live certificate CodeLens. |
| [0016-SecurityAndSandboxing.md](0016-SecurityAndSandboxing.md) (`[SECURITY-UNSAFE]`) | Capability gates and `--unsafe` restriction | Clarifies that verified soft-coded emitters and safe-mode lowering hooks are permitted under `--sandbox`; `--unsafe` remains quarantined to Tier V4 and rejected with `--sandbox`. |
| [0022-WebAssemblyTarget.md](0022-WebAssemblyTarget.md) (`[WASM-TARGET-DIRECT]`) | Direct WebAssembly emitter without LLVM | Becomes a first-class soft-coded target `@osprey/target-wasm` with binary lifter `lift_wasm` and `WasmSemantics` verified in Osprey's proof kernel. |
| [0034-GPUComputation.md](../runtime/0034-GPUComputation.md) (`[GPU-KERNEL-EXTRACT]`) | Host-device bit-exact GPU kernels | GPU kernel targets (`@osprey/target-mlir`, `@osprey/target-spirv`, `@osprey/target-wgsl`, `@osprey/target-metal`) plug into `CoreOpKind::GpuKernelLaunch` with Lean-MLIR semantics and DimSum host↔device wrappers. |

---

## 11. Verification Gates and Adversarial Controls `[SOFT-IR-VERIFICATION]`

No phase of `[SOFT-IR-PLAN]` closes without passing every applicable gate across GC, ARC, Ownership (where accepted), and WebAssembly (`wasm32`/`wasm32-direct`):

1. **Multi-Target Golden Parity:** Every verified target executes the portable corpus in `src/osprey/tests/` and matches native `.expectedoutput` goldens byte for byte (`[TARGET-ADD-GOLDEN]`).
2. **Closed-Front Enforcement:** CI asserts that adding a new soft-coded target package modifies zero files in `osprey-syntax`, `osprey-ast`, `osprey-types`, or `osprey-codegen` (`[TARGET-ADD-CLOSED]`).
3. **Determinism Double-Run:** Every soft-coded emitter and lowering hook runs twice on two hosts in CI; any byte of difference in emitted artifact or `EmissionCertificate` fails the build (`[EXPAND-VERIFY]`).
4. **Mandatory Single-Instruction Mutation Suite (`[SOFT-IR-MUTATION]`):** Every verified emitter and hook ships with adversarial mutants that MUST be rejected by the Mandatory Output Verification Gate (producing zero artifact):
   - dropped arithmetic overflow check / wrong `nsw` flag;
   - memory leak, double-free, early-free, and stale-phi mutants (`[IR-LEAN-MUTATION]`);
   - off-by-one field/buffer offset or mismatched pointer width (`32` vs `64`);
   - unrecognized opcode smuggled on a reachable branch;
   - forged `EmissionCertificate` digest, mismatched theorem statement, or forbidden axiom (`sorryAx` / `Classical.choice` where pure executable refinement is required);
   - hook citing an unverified fact without a valid `kernelReceiptDigest`.
5. **Security Attack Suite:** Rejects emitters/hooks attempting undeclared file read, network access, clock/env read, step/memory exhaustion, register/label hygiene capture, dependency hook activation without root allowlist, and `--unsafe` combined with `--sandbox` or `--verify-output=strict`.
6. **Proof-Coverage Ratchet:** Every shipped soft-coded target and lowering pass records its verified emitted IR figures via `make -C src/osprey/examples/proof proof-coverage-record`; the emitted IR score only ratchets upward (`[PROOF-COVERAGE-RATCHET]`).

---

## 12. Scholarly References `[SOFT-IR-REFERENCES]`

### Multi-Stage Programming, Partial Evaluation, and Tagless-Final Compilation

- [Carette, Kiselyov and Shan 2009, *Finally tagless, partially evaluated: Tagless staged interpreters for simpler typed languages*, JFP 19(5)](https://doi.org/10.1017/S0956796809007205): typed extensible tagless-final algebras for multi-target interpretation and compilation (`[SOFT-IR-ALGEBRA]`).
- [Davies and Pfenning 2001, *A modal analysis of staged computation*, JACM 48(3)](https://www.cs.cmu.edu/~fp/papers/jacm00.pdf): modal typing of staged code fragments.
- [Futamura 1999, *Partial evaluation of computation process — an approach to a compiler-compiler*, HOSC 12(4)](https://doi.org/10.1023/A:1010095604496): Futamura projections linking staged specialization to compilation.
- [Kameyama, Kiselyov and Shan 2011, *Shifting the stage: Staging with delimited control*, JFP 21(6)](https://doi.org/10.1017/S0956796811000256): safe interaction between compile-time effects and staging.
- [Kiselyov 2014, *The design and implementation of BER MetaOCaml*, FLOPS](https://okmij.org/ftp/meta-programming/ber-design.pdf): scope-extrusion prevention and effectful code generation.
- [Kovács 2022, *Staged compilation with two-level type theory*, ICFP](https://arxiv.org/pdf/2209.09729): guaranteed zero-residue erasure of the compile-time stage (`[SOFT-IR-INV-ZERO-RESIDUE]`).
- [Rompf and Odersky 2010, *Lightweight modular staging: a pragmatic approach to runtime code generation and compiled DSLs*, GPCE](https://doi.org/10.1145/1868294.1868314): multi-target staged IR construction and domain-specific code generation.
- [Stucki, Biboudis and Odersky 2018, *A practical unification of multi-stage programming and macros*, GPCE](https://biboudis.github.io/papers/pcp-gpce18.pdf): phase consistency unifying staging and macros.
- [Taha and Sheard 2000, *MetaML and multi-stage programming with explicit annotations*, TCS 248](https://doi.org/10.1016/S0304-3975(00)00053-0): foundational multi-stage type soundness.
- [Xie, Pickering, Löh, Wu, Yallop and Wang 2022, *Staging with class*, POPL](https://www.cl.cam.ac.uk/~jdy22/papers/staging-with-class.pdf) & [Xie, White, Nicole and Yallop 2023, *MacoCaml: staging composable and compilable macros*, ICFP](https://www.cl.cam.ac.uk/~jdy22/papers/macocaml-staging-composable-and-compilable-macros.pdf): phase-separated composable macros with constraints/effects.

### Macros-as-Compilers, Nanopass Lowering, and Typed Elaboration

- [Chang, Knauth and Greenman 2017, *Type systems as macros*, POPL](https://doi.org/10.1145/3009837.3009886) & [Chang, Ballantyne, Turner and Bowman 2020, *Dependent type systems as macros*, POPL](https://doi.org/10.1145/3371071): Turnstile/Turnstile+ typed compilation as hygienic macro expansion.
- [Christiansen and Brady 2016, *Elaborator reflection: extending Idris in Idris*, ICFP](https://doi.org/10.1145/2951913.2951932): compiler services exposed as a typed compile-time effect (`[SOFT-IR-ALGEBRA]`).
- [Flatt 2016, *Binding as sets of scopes*, POPL](https://www.cs.utah.edu/plt/publications/popl16-f.pdf): scope-set hygiene generalized to target quasiquotes (`[SOFT-IR-OUTPUT-QUASI]`).
- [Keep and Dybvig 2013, *A nanopass framework for commercial compiler development*, ICFP](https://doi.org/10.1145/2500365.2500618): composable typed nanopass lowering pipelines (`[SOFT-IR-NANOPASS]`).
- [Lattner et al. 2021, *MLIR: Scaling compiler infrastructure for domain specific computation*, CGO](https://doi.org/10.1109/CGO51591.2021.9370308): extensible multi-level SSA dialects with nested regions.
- [Mokhov, Mitchell and Peyton Jones 2018, *Build systems à la carte*, ICFP](https://www.microsoft.com/en-us/research/uploads/prod/2018/03/build-systems.pdf): demand-driven cached dependency tracking with early cutoff (`[SOFT-IR-CACHE]`).
- [Ullrich and de Moura 2020, *Beyond notations: Hygienic macro expansion for theorem proving languages*, IJCAR](https://doi.org/10.1007/978-3-030-51054-1_10) & [de Moura and Ullrich 2021, *The Lean 4 theorem prover and programming language*, CADE](https://doi.org/10.1007/978-3-030-79876-5_37): uniform hygienic elaboration and metaprogramming separated from a small trusted kernel.

### Verified Multi-Target Compilation, Translation Validation, and Proof-Carrying Output

- [Andreotti et al. 2023, *Carcara: An efficient proof checker and elaborator for SMT proofs in the Alethe format*, TACAS](https://doi.org/10.1007/978-3-031-30823-9_19) & [Schurr et al. 2021, *Alethe: Towards a generic SMT proof format*, PxTP](https://doi.org/10.4204/EPTCS.336.6) & [Mohamed et al. 2025, *lean-smt*, CAV](https://doi.org/10.48550/arXiv.2505.15796): kernel-reconstructed SMT certificates (`[SOFT-IR-TIER-V2]`).
- [Barendregt and Wiedijk 2005, *The challenge of computer mathematics*, Phil. Trans. R. Soc. A](https://doi.org/10.1098/rsta.2005.1650): the de Bruijn criterion (`[SOFT-IR-INV-DEBRUIJN]`).
- [Bhat, Keizer, Hughes, Goens and Grosser 2024, *Verifying peephole rewriting in SSA compiler IRs*, ITP](https://doi.org/10.4230/LIPIcs.ITP.2024.9): Lean-MLIR generic SSA-with-regions dialect formalization and verified rewriting (`[SOFT-IR-TIER-V1]`, `[SOFT-IR-SEM-SCAFFOLD]`).
- [Cruz-Filipe, Heule, Hunt, Kaufmann and Schneider-Kamp 2017, *Efficient certified RAT verification*, CADE](https://doi.org/10.1007/978-3-319-63046-5_14): linear-time kernel-checked LRAT bitvector proofs (`[SOFT-IR-TIER-V2]`).
- [Flatt, Coward, Willsey, Tatlock and Panchekha 2022, *Small proofs from congruence closure*, FMCAD](https://doi.org/10.34727/2022/isbn.978-3-85448-053-2_13): `O(n log n)` certifying e-graph equality saturation (`[SOFT-IR-TIER-V2]`).
- [Kasampalis, Park, Lin, Adve and Roșu 2021, *Language-parametric compiler validation with application to LLVM*, ASPLOS](https://daejunpark.github.io/papers/asplos21.pdf): `Keq` language-parametric cut-bisimulation across heterogeneous IRs (`[SOFT-IR-TIER-V2]`).
- [Koenig and Shao 2021, *CompCertO: Compiling certified open C components*, PLDI](https://flint.cs.yale.edu/certikos/publications/compcerto.pdf): simulation conventions and open-component certified linking (`[SOFT-IR-SEMANTICS-PKG]`, `[SOFT-IR-COMPOSE]`).
- [Kumar, Myreen, Norrish and Owens 2014, *CakeML: A verified implementation of ML*, POPL](https://doi.org/10.1145/2535838.2535841) & [Tan, Myreen, Kumar, Fox, Owens and Norrish 2019, *The verified CakeML compiler backend*, JFP 29](https://doi.org/10.1017/S0956796818000229): end-to-end verified functional compilation across multiple targets.
- [Leroy 2009, *Formal verification of a realistic compiler*, CACM 52(7)](https://doi.org/10.1145/1538788.1538814): CompCert behavioral refinement (`Target ⊑ Source`).
- [Lopes, Lee, Hur, Liu and Regehr 2021, *Alive2: Bounded translation validation for LLVM*, PLDI](https://doi.org/10.1145/3453483.3454030): exact LLVM poison, `undef`, and memory refinement validation (`[SOFT-IR-TIER-V2]`).
- [Necula 1997, *Proof-carrying code*, POPL](https://doi.org/10.1145/263699.263712) & [Necula 2000, *Translation validation for an optimizing compiler*, PLDI](https://doi.org/10.1145/349299.349314): proof-carrying artifacts and per-compilation simulation inference (`[SOFT-IR-CERT]`).
- [Patterson and Ahmed 2019, *The next 700 compiler correctness theorems*, ICFP](https://doi.org/10.1145/3341689): compositional compiler correctness across mixed compilation paths (`[SOFT-IR-COMPOSE]`).
- [Pnueli, Siegel and Singerman 1998, *Translation validation*, TACAS](https://doi.org/10.1007/BFb0054170): foundational per-run translation validation.
- [Sammler, Spies, Song, D'Osualdo, Krebbers, Garg and Dreyer 2023, *DimSum: A decentralized approach to multi-language semantics and verification*, POPL](https://doi.org/10.1145/3571220): decentralized multi-target semantics, refinement wrappers, and safe horizontal composition (`[SOFT-IR-SEMANTICS-PKG]`, `[SOFT-IR-COMPOSE]`, `[SOFT-IR-POLYTARGET]`).
- [Watt 2018, *Mechanising and verifying the WebAssembly specification*, CPP](https://doi.org/10.1145/3167082) & [Watt, Rao, Pichon-Pharabod, Bodin and Gardner 2021, *Two mechanisations of WebAssembly 1.0*, FM](https://doi.org/10.1007/978-3-030-90870-6_4): WasmCert mechanized WebAssembly semantics (`[SOFT-IR-MULTITARGET]`).
- [Zakowski, Beck, Yoon, Zaichuk, Zaliva and Zdancewic 2021, *Modular, compositional, and executable formal semantics for LLVM IR*, ICFP](https://doi.org/10.1145/3473572) & [Zhao, Nagarakatte, Martin and Zdancewic 2012, *Formalizing the LLVM intermediate representation for verified program transformations*, POPL](https://doi.org/10.1145/2103656.2103709): Vellvm/VIR executable LLVM formal semantics.
