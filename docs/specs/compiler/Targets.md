# Targets [TARGET]

Status: specified; only the AST model ([TARGET-STAGES-MODELS]) is built. Delivery is tracked in [the targets plan](../../plans/targets/compile-targets-and-code-generation.md#target-model-and-emitters-target-plan) and [the soft-coded IR plan](../../plans/targets/soft-coded-ir-and-verified-emitters.md). The full comptime soft-coded IR architecture, typed lowering hooks, and mandatory output formal verification gate are specified in [Soft-Coded Output IR (`[SOFT-IR]`)](SoftCodedIR.md). The choice of toolkits is argued in [WASM-TARGET-DIRECT-WHY](0022-WebAssemblyTarget.md#why-direct-wasm-wasm-target-direct-why).

A **target** decides where a program runs, what file is produced and which output language the compiler writes. This is the one contract every target meets. Each target's own rules stay in its own document ([WebAssembly](0022-WebAssemblyTarget.md), [iOS](iOSCodegen.md), [Android](AndroidCodegen.md), [embedded](EmbeddedTargets.md), [KLEE](KleeCodegen.md)).

## Why [TARGET-AIM]

A target can be added without changing this repository. Today a target is a string the compiler matches in several places, and one emitter writes LLVM IR for all of them. Here a target is a value and an emitter a replaceable Level-1c comptime handler (`Emit<T>` in [SoftCodedIR](SoftCodedIR.md)): LLVM is strictly one target among peers, a new target is data plus a soft-coded emitter and formal semantics package, and both may live in a user package ([TARGET-EXTERNAL], [SOFT-IR-COMPILER](SoftCodedIR.md#53-mode-1--compiler-level-soft-coded-target-specification-soft-ir-compiler)).

## Stages [TARGET-STAGES]

```mermaid
flowchart LR
  A[Source in one flavor] --> S[Flavor CST]
  S --> B[Canonical AST]
  B --> C[Level 1a Expansion and Level 1b Checking]
  C --> D[Typed Lowered CoreIR + VerifiedFacts]
  D --> E[Level 1c Emit<T> Handlers / Emitters]
  H[Verified Lowering Hooks, safe mode] -.-> E
  E --> V[Mandatory Verification Gate: lift_T + Proof Kernel]
  V --> F[Certified Output Units]
  F --> G[Steps: optimise, link, package]
  U[Tier V4 Raw Hooks, --unsafe only] -.-> F
```

- `[TARGET-STAGES-FLAVOR]` Each flavor parses its source to its own concrete syntax tree (CST) and lowers that to the one canonical AST ([FLAVOR-BOUNDARY](../language/0023-LanguageFlavors.md#canonical-ast-boundary)). Nothing after the canonical AST knows the flavor, so a new flavor needs no work per target.
- `[TARGET-STAGES-MODELS]` The canonical AST and the lowered program (`CoreIR`) are each declared in one typeDiagram model, and their code is generated from it. The AST's model is `src/toolchain/schemas/ast.td`; `make models` generates the Rust types of `src/toolchain/crates/osprey-ast`, and a committed copy that differs fails the build. The lowered program's schema is `src/toolchain/schemas/core_ir.td` ([SOFT-IR-CORE-SCHEMA](SoftCodedIR.md#41-schema-authority-soft-ir-core-schema), not yet built). The expansion protocol's `Syntax`, `Declaration`, and `EmitRequest` ([EXPAND-PROTOCOL](ExpansionEngine.md#protocol-expand-protocol)) encode the same models.
- `[TARGET-STAGES-FRONT]` Parsing, expansion and checking do not know the emitter. They read the target only through its description ([TARGET-MODEL]) and its capabilities ([TARGET-CAPS]).
- `[TARGET-STAGES-EXPANDED]` Level-1a expansion is complete before lowering. No front-end invocation, level-1a value or unexpanded syntax macro reaches an emitter ([META-TARGET-BEFORE](../language/0056-Metaprogramming.md#targets-meta-target)); Level-1c soft-coded emission and lowering hooks then run over `CoreIR` ([SOFT-IR-STAGES](SoftCodedIR.md#51-three-stage-staged-continuum-soft-ir-stages)).
- `[TARGET-STAGES-ONE]` Every construct has one default lowering and one default emission per emitter. A second selectable default is duplication and is not allowed; scoped overrides enter cleanly through verified partial `Emit<T>` hooks ([SOFT-IR-HOOK](SoftCodedIR.md#55-mode-2--scoped-lowering-hooks-with-full-semantic-context-soft-ir-hook)).

## Target description [TARGET-MODEL]

The shape, not the final field list:

```typeDiagram
typeDiagram
alias Capability = String
union Emitter { Llvm {} Wasm {} External { package: String } }
union Artifact { Executable {} HostArchive {} WasmModule {} PythonLibrary {} SymbolicModule {} }
union Step { Clang {} Lld {} WasmLd {} WasmOpt {} Archive {} External { package: String } }
union Memory { Gc {} Arc {} Ownership {} }
type Platform { triple: String pointerBits: Int }
type Target { name: String platform: Platform emitter: Emitter artifact: Artifact steps: List<Step> memory: List<Memory> capabilities: List<Capability> runtime: String }
```

- `[TARGET-MODEL-AXES]` The fields are independent: `wasm32` and `wasm32-direct` differ only in emitter and steps.
- `[TARGET-MODEL-TABLE]` One table of `Target` values is the only list of targets: the rows the toolchain ships, then the rows the project and its named packages declare ([TARGET-EXTERNAL]). The `--target` parser, the usage text, every diagnostic that names a target and the documentation are produced from it. No code matches on a target's name.
- `[TARGET-MODEL-INTERNAL]` A row may be internal: a subcommand selects it and `--target` does not offer it. The symbolic row that `osprey hunt` uses is one ([SYMEX-CODEGEN](KleeCodegen.md#symbolic-codegen-symex-codegen)). What differs for it, such as ending a fatal path with `abort`, is a field of its row, never a second lowering ([TARGET-STAGES-ONE]).
- `[TARGET-MODEL-TEXT]` A flag that prints an emitter's text form belongs to that emitter. `--llvm` is an error on a target whose emitter is not LLVM, as `--wat` is on one whose emitter is not WebAssembly ([WASM-TARGET-DIRECT-TEXT](0022-WebAssemblyTarget.md#direct-emitter-wasm-target-direct)).
- `[TARGET-MODEL-NAMES]` `--target=<name>` selects one row. The names that exist today keep their meaning: `native`, `wasm32`, `ios`, `ios-sim`, `macos`, `android-arm64`, `android-x64`, `linux-x64`, `linux-arm64`, `windows-x64` and `python`. All use the LLVM emitter. `wasm32-direct` is added ([WASM-TARGET-DIRECT](0022-WebAssemblyTarget.md#direct-emitter-wasm-target-direct)).

## Capabilities [TARGET-CAPS]

- A capability is a named facility a program may need: fibers, sockets, files, processes, terminal, foreign calls, one-shot continuations, GPU kernels.
- The checker collects the capabilities a program needs. A target that lacks one rejects the program before lowering, with an error that names the feature and the target. This is the existing rule ([WASM-TARGET-CAPABILITIES](0022-WebAssemblyTarget.md#target-capability-checking-wasm-target-capabilities)), read from the target's row, not from a match on its name.
- Multishot is deferred ([MULTI-DEFERRED](../language/0017-AlgebraicEffects.md#multiplicity--multi-axis)). Under the [target error model](../../plans/safety/error-model.md), `control abort -> never` (and `try`) lower without capturing a continuation on every target ([`abort_needs_no_continuation`](../../../src/toolchain/benchmarks/proof/error-model/SpecConsistencyProofs.lean)); only a `once` control operation needs the one-shot capability (shipped wasm32 and mobile targets still require it for `abort` until Draft 7 lands).

## Lowered program [TARGET-LOWERED]

The lowered program (`CoreIR`, declared in `src/toolchain/schemas/core_ir.td`, [SOFT-IR-CORE](SoftCodedIR.md#4-the-typed-lowered-core-ir-coreir-and-lowercontext-soft-ir-core)) is the only program an emitter reads.

- It makes explicit what the emitter must not decide: closure conversion, ADT layout, the effect operation table, fiber and channel operations, resumable regions, the calling convention of each function, which calls are tail calls, memory operations (retain, release, roots, Perceus reuse tokens), resolved monomorphized types/layouts, kernel-checked `VerifiedFacts` ([SOFT-IR-CORE-FACTS-SOUND](SoftCodedIR.md#42-structural-semantic-and-fact-rules-soft-ir-core-rules)), and every runtime import.
- `[TARGET-LOWERED-STRUCTURED]` Control flow stays structured: blocks, branches, loops, matches and handler regions with SSA dominance verified before emission, never arbitrary jumps.
- `[TARGET-LOWERED-NEUTRAL]` It names no output language. Differences between platforms reach it only as fields of the target description, such as pointer width.
- `[TARGET-LOWERED-ORIGIN]` Every node keeps its origin: the source span, flavor and chain of invocations that produced it ([META-KERNEL-ORIGIN](../language/0056-Metaprogramming.md#kernel-meta-kernel)).

## Emitter contract [TARGET-EMIT]

An emitter turns a lowered program (`CoreIR`) and a target description into output units — implemented either as a Level-1c compile-time total handler for `Emit<T>` ([SOFT-IR-COMPILER](SoftCodedIR.md#53-mode-1--compiler-level-soft-coded-target-specification-soft-ir-compiler)) or as a native/external worker behind the exact same contract.

- `[TARGET-EMIT-INPUT]` It reads nothing else: no source text, no AST, no environment variable that changes the output.
- `[TARGET-EMIT-DETERMINISTIC]` The same input gives the same bytes on every host.
- `[TARGET-EMIT-EXPLICIT]` Every failure is a typed error. An emitter never panics, aborts or exits ([FAILURE-EXPLICIT]).
- `[TARGET-EMIT-REGION]` Output is made of **units**. A unit is the output of one function, or of one expression taken as a function of its free variables. It has one entry and one exit, a declared list of inputs and one result. A unit never depends on the internal names, registers or stack state of another unit.
- `[TARGET-EMIT-BOUNDARY]` Each emitter publishes how every Osprey type is represented at a unit boundary — formalized as its CompCertO/DimSum simulation convention `Conv_T` ([SOFT-IR-SEMANTICS-PKG](SoftCodedIR.md#71-decentralized-semantic-contract-per-target-soft-ir-semantics-pkg)). Host ABIs, debuggers and lowering hooks read that one description.
- `[TARGET-EMIT-MAP]` The emitter returns a map from each unit to its origin and to its place in the output. Debug information, coverage, profiles, verification lifters (`lift_T`) and hooks use it.
- `[TARGET-EMIT-PROOF]` Every verified emitter has a `TargetSemantics<T>` package, passes the Mandatory Output Verification Gate ([SOFT-IR-GATE-MANDATORY](SoftCodedIR.md#74-mandatory-gate-policy-soft-ir-gate-mandatory)), and carries a proof coverage figure and floor; any shipped emitter without them fails CI ([PROOF-COVERAGE-EMITTER](../tooling/ProofCoverage.md#emitters-and-targets-proof-coverage-emitter)).
- `[TARGET-EMIT-STEPS]` What runs after emission is the target's list of steps. A step that is a separate program is found at build time; a missing optional step is a warning that names the step and the remedy, and a missing required step is an error.

## Adding a target [TARGET-ADD]

- A target with an existing emitter is one row in the table, a runtime build, a manifest of the corpus programs it rejects and a CI row.
- A target with a new output language adds one soft-coded emitter that meets [TARGET-EMIT] and [SOFT-IR-COMPILER](SoftCodedIR.md#53-mode-1--compiler-level-soft-coded-target-specification-soft-ir-compiler) plus its `TargetSemantics<T>` package. WebAssembly, MLIR/GPU dialects (SPIR-V, WGSL, Metal MSL), JavaScript, Python, Dart, UB-free C, .NET, direct native ISAs, and custom domain targets all enter this way as peers of LLVM; GPU kernels enter at the kernel seam ([GPU-KERNEL-EXTRACT](../runtime/0034-GPUComputation.md)).
- `[TARGET-ADD-CLOSED]` Adding a target changes no file in the parser, the checker, the expander or the lowering. A test fails if it does.
- `[TARGET-ADD-GOLDEN]` Every target whose artifact runs prints the same bytes as the native goldens for every program it accepts. A target whose artifact is analysed, not run, has its own corpus check ([SYMEX-CORPUS](../tooling/SymbolicExecution.md)).

## Targets outside this repository [TARGET-EXTERNAL]

Not started. A package adds a target without a fork, as a package adds a macro ([EXPAND](ExpansionEngine.md)) or a type discipline ([TYPES-DISCIPLINE-PROTOCOL](../language/0050-TypeDisciplines.md#checker-protocol-types-discipline-protocol)). The flavors, the canonical AST, the checker and the `CoreIR` lowering are not extension points.

- `[TARGET-EXTERNAL-DATA]` A project or package declares a whole row in its manifest under `[target.<name>]`. A row that uses an emitter and steps the toolchain ships needs no code: a new platform is data, a runtime build and its corpus manifest.
- `[TARGET-EXTERNAL-EMITTER]` A package may ship a soft-coded emitter or step either as a Level-1c Osprey `Emit<T>` handler ([SOFT-IR-COMPILER](SoftCodedIR.md#53-mode-1--compiler-level-soft-coded-target-specification-soft-ir-compiler)) or as an external worker program. It receives `CoreIR` (`core_ir.td`) and `TargetInfo` and returns output units, `OriginMap` ([TARGET-EMIT-MAP]) and optional `ProofHints` in messages generated from the typeDiagram models and framed as tdbin. It runs under the expansion engine's runner and its rules: evaluator, persistent worker, or WebAssembly in the built-in engine, sandboxed, with a deadline, identified by content hash in the lock file ([EXPAND-SHARED](ExpansionEngine.md#shared-infrastructure-expand-shared), [EXPAND-SANDBOX](ExpansionEngine.md#sandbox-expand-sandbox)).
- `[TARGET-EXTERNAL-VERSION]` The `CoreIR` model has a version. An emitter built for another version is refused with a diagnostic that names both.
- `[TARGET-EXTERNAL-NAMED]` A dependency's target, emitter, hook or step is used only when the root project names that package in its target profile. A name that collides with a shipped row is an error.
- `[TARGET-EXTERNAL-CONTRACT]` An external emitter meets [TARGET-EMIT]. The toolchain ships the conformance run that checks it from outside: the same bytes twice and on two hosts, the unit boundary, and the native goldens for every program the target accepts.
- `[TARGET-EXTERNAL-PROOF]` Under [SOFT-IR-GATE-MANDATORY](SoftCodedIR.md#74-mandatory-gate-policy-soft-ir-gate-mandatory), a verified external target MUST ship a `TargetSemantics<T>` package (`Sem_T`, `lift_T`, `Conv_T`, aided by `@osprey/target-semantics`) and produce a kernel-checked `EmissionCertificate` for every emitted unit; it gets its own proof-coverage figure and floor from the same tooling. An experimental target without `TargetSemantics<T>` is **refused in default/strict mode and under `--sandbox` or CI release gates**: using it requires explicit CLI opt-in `--allow-unverified-target=<name>`, emits a loud warning on every build (`warning: target '<name>' has no formal verification model; output is NOT formally verified.`), is stamped `UNVERIFIED_TARGET` in `trusted.json`, and counts as `0%` verified.
- `[TARGET-EXTERNAL-SAFE]` Using a verified external emitter is safe mode (permitted under `--sandbox`). The browser compiler runs only verified emitters delivered as WebAssembly.

## Target profiles [TARGET-PROFILE]

A project may name its own target in `osprey.toml` as `[target.<name>]`. A profile names a row of the table as its base, or declares a whole row ([TARGET-EXTERNAL-DATA]), and may set: the packages whose targets, emitters, verified hooks and steps are permitted ([TARGET-EXTERNAL-NAMED]), explicit hook precedence order ([SOFT-IR-HOOK-ORDER](SoftCodedIR.md#55-mode-2--scoped-lowering-hooks-with-full-semantic-context-soft-ir-hook)), the module of effect substitutions for that target ([META-EFFECTS-LOCAL-SELECT](../language/0056-Metaprogramming.md#locality-meta-effects-local)), whether optional steps run, and the packages whose hooks are permitted ([TARGET-HOOK-PACKAGES]). A profile cannot turn on unsafe mode or disable strict output verification.

## Unsafe mode [TARGET-UNSAFE]

Unsafe mode is a quarantined Tier V4 mode of the compiler, not of the language ([SOFT-IR-TIER-V4](SoftCodedIR.md#73-the-4-tier-proof-carrying-verification-ladder-soft-ir-ladder)). It exists **only** for unverified raw output hooks during hardware bring-up or prototyping; **verified lowering hooks ([SOFT-IR-HOOK](SoftCodedIR.md#55-mode-2--scoped-lowering-hooks-with-full-semantic-context-soft-ir-hook)) operate in safe mode without `--unsafe`.**

- `[TARGET-UNSAFE-FLAG]` Only the `--unsafe` CLI flag turns unsafe raw hooks on (and `--allow-unverified-target=<name>` for unverified bring-up targets). No environment variable, manifest key, target profile, source pragma or package can.
- `[TARGET-UNSAFE-SANDBOX]` `--unsafe` with `--sandbox` or `--verify-output=strict` is an error ([SECURITY-UNSAFE](0016-SecurityAndSandboxing.md#unsafe-mode-security-unsafe)). The browser compiler, which runs the playground, and CI release gates have no unsafe mode.
- `[TARGET-UNSAFE-SAID]` An unsafe build says so on every run: one line with the number of unverified hooks applied. A safe build of a program that contains `unsafe`-marked raw hooks prints one warning: `warning: 3 unverified unsafe output hooks were not applied because this build is safe. Pass --unsafe to apply them, or provide a verified lowering hook.`
- `[TARGET-UNSAFE-KEY]` The mode and the content hash of every applied hook are part of every cache key and of `trusted.json`.

## Output hooks [TARGET-HOOK]

Not started. The full contract for **verified safe-mode lowering hooks** (partial `static handler Emit<T>` with full type, layout, effect, ownership and kernel-checked `VerifiedFacts` via `LowerReflect`) is specified in [SoftCodedIR (`[SOFT-IR-HOOK]`)](SoftCodedIR.md#55-mode-2--scoped-lowering-hooks-with-full-semantic-context-soft-ir-hook). This section states the unit-level boundary rules shared by both verified hooks (safe mode, default) and quarantined Tier V4 `unsafe` raw hooks.

An output hook overrides the target emission of one function, expression, block, loop, GPU kernel, or matched `CoreIR` construct pattern.

- `[TARGET-HOOK-SITE]` A hook may be attached to one function, one expression or block, or declared as a scoped type-/construct-directed lowering hook ([SOFT-IR-HOOK](SoftCodedIR.md#55-mode-2--scoped-lowering-hooks-with-full-semantic-context-soft-ir-hook)). It uses the declaration attribute and block shapes the grammar already has ([META-SYNTAX-SHAPES](../language/0056-Metaprogramming.md#syntax-macros-meta-syntax)). Verified hooks require no `unsafe` keyword; only quarantined Tier V4 raw hooks require the word `unsafe` at the site so a reader sees that output verification is bypassed. The spelling is fixed per flavor in [the metaprogramming plan](../../plans/language/compile-time-metaprogramming.md#surface-syntax).
- `[TARGET-HOOK-OUTLINE]` A hook on an expression means the same as moving that expression into a single-entry, single-exit `CoreUnit` whose parameters are its free variables, in order of first use, and hooking that unit.
- `[TARGET-HOOK-BODY]` The Osprey body stays and is the authoritative `Sem_CoreIR` meaning of the code. Callers are checked against its signature and effect row. Targets without a matching hook compile the body. Compile-time evaluation always runs the body, never the hook.
- `[TARGET-HOOK-EMITTER]` A hook names one target/emitter. A target with another emitter compiles the body. Precedence and ambiguity refusal are governed by [SOFT-IR-HOOK-ORDER](SoftCodedIR.md#55-mode-2--scoped-lowering-hooks-with-full-semantic-context-soft-ir-hook).
- `[TARGET-HOOK-FORM]` A hook builds typed target output (`TargetFragment<T>`) via intrinsic typed IR builders, hygienic typed target quasiquotes (`llvm{...}`, `wat{...}`, `mlir{...}`, `wgsl{...}`, `js{...}`, `c{...}`), or a Level-1c worker — with full `LowerReflect` access to resolved types, layouts, effects, ownership, `VerifiedFacts` and target capabilities ([SOFT-IR-TYPED-OUTPUT](SoftCodedIR.md#56-three-typed-output-construction-strata-soft-ir-typed-output)).
- `[TARGET-HOOK-CHECK]` Every hook's output MUST parse via `lift_T`, satisfy the unit boundary (`Conv_T`, [TARGET-EMIT-BOUNDARY]), and pass the target's native validator. **For verified safe-mode hooks (default), it MUST additionally pass the Mandatory Output Verification Gate (Tier V1, V2, or V3) and obtain a kernel-checked `EmissionCertificate` ([SOFT-IR-GATE-MANDATORY](SoftCodedIR.md#74-mandatory-gate-policy-soft-ir-gate-mandatory)).** Any failure is a hard compile error at the hook and writes zero artifact.
- `[TARGET-HOOK-FORFEIT]` **Verified safe-mode hooks forfeit NOTHING:** by DimSum/CompCertO horizontal compositionality ([SOFT-IR-COMPOSE](SoftCodedIR.md#72-horizontal-compositionality-theorem-why-verified-hooks-are-safe-soft-ir-compose)), a certified hook preserves memory safety, ownership invariants, `[FAILURE-EXPLICIT]`, agreement with compile-time evaluation, and every source contract proved under `[VERIFY]`. Only a quarantined Tier V4 `--unsafe` raw hook forfeits those guarantees for its replaced unit.
- `[TARGET-HOOK-RECORD]` Every applied hook is listed in `trusted.json` and `EmissionCertificate` with its package, site, target, content hash, and verification tier. Proof coverage reports a kernel-certified safe-mode hook as **verified**, and reports any Tier V4 `--unsafe` hooked unit as *output not verified* (`0%`), never as verified.
- `[TARGET-HOOK-PACKAGES]` A package that contains hooks says so in its manifest (`[lowering-hooks]`). A dependency's hooks are applied only when the root project names that package in its target profile; root builds apply the root project's own hooks only unless dependency packages are allowlisted.
- `[TARGET-HOOK-KERNEL]` Among the metaprogramming kernel rules, a **verified** lowering hook replaces Osprey AST recheck (`[META-KERNEL-RECHECK]`) with the stronger **Mandatory Output Verification Gate** (`[SOFT-IR-GATE-MANDATORY]`) and retains target-level scope-set hygiene (`[SOFT-IR-OUTPUT-QUASI]`), static parse, additivity, origin, purity, explicit failure and termination ([META-TARGET-HOOK](../language/0056-Metaprogramming.md#targets-meta-target)). Only a quarantined Tier V4 `--unsafe` hook gives up verification and hygiene.

## Verification [TARGET-VERIFY]

- The table drives the tests: every target in it has a corpus run ([TARGET-ADD-GOLDEN]), and a target without one fails CI.
- An external or soft-coded emitter that breaks a rule of [TARGET-EXTERNAL] or [SOFT-IR-VERIFY](SoftCodedIR.md#7-mandatory-output-formal-verification-gate-soft-ir-verify) is refused with its diagnostic: an unlisted binary, a package the root did not name, a model version mismatch, output that differs between two runs, a missing `TargetSemantics<T>` in strict mode, or a failing `EmissionCertificate`.
- Moving the existing targets onto this contract changes no output byte.
- The lowering's origin map, the unit boundary rule (`Conv_T`), DimSum horizontal hook compositionality, and the width rules are stated and checked with Osprey's proof kernel.
- Every hook has a differential test (body vs hooked output printing identical bytes) and a single-instruction mutation twin that MUST fail the Mandatory Output Verification Gate ([SOFT-IR-MUTATION](SoftCodedIR.md#11-verification-gates-and-adversarial-controls-soft-ir-verification)).
- An attack suite covers both safe-mode hooks and quarantined unsafe mode: `--unsafe` with `--sandbox` or `--verify-output=strict`, a hook in a dependency the root did not name, a hook whose output fails the lifter/verifier/refinement gate, a forged certificate, an unreceipted `VerifiedFact`, and a hook that names another unit's internals. Each is refused with its diagnostic and writes zero artifact.
