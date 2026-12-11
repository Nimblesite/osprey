# Targets [TARGET]

Status: specified; only the AST model ([TARGET-STAGES-MODELS]) is built. Delivery is tracked in [the targets plan](../../plans/compile-targets-and-code-generation.md#target-model-and-emitters-target-plan). The choice of toolkits is argued in the [backend toolkit research](../../research/backend-toolkits/README.md).

A **target** decides where a program runs, what file is produced and which output language the compiler writes. This is the one contract every target meets. Each target's own rules stay in its own document ([WebAssembly](0022-WebAssemblyTarget.md), [iOS](iOSCodegen.md), [Android](AndroidCodegen.md), [embedded](EmbeddedTargets.md), [KLEE](KleeCodegen.md)).

## Why [TARGET-AIM]

A target can be added without changing this repository. Today a target is a string the compiler matches in several places, and one emitter writes LLVM IR for all of them. Here a target is a value and an emitter a replaceable part: a new target is data plus, at most, one new emitter, and both may live in a package ([TARGET-EXTERNAL]).

## Stages [TARGET-STAGES]

```mermaid
flowchart LR
  A[Source in one flavor] --> S[Flavor CST]
  S --> B[Canonical AST]
  B --> C[Expansion and checking]
  C --> D[Lowered program]
  D --> E[Emitter]
  E --> F[Output units]
  F --> G[Steps: optimise, link, package]
  H[Output hooks, unsafe only] -.-> F
```

- `[TARGET-STAGES-FLAVOR]` Each flavor parses its source to its own concrete syntax tree (CST) and lowers that to the one canonical AST ([FLAVOR-BOUNDARY](../language/0023-LanguageFlavors.md#canonical-ast-boundary)). Nothing after the canonical AST knows the flavor, so a new flavor needs no work per target.
- `[TARGET-STAGES-MODELS]` The canonical AST and the lowered program are each declared in one typeDiagram model, and their code is generated from it. The AST's model is `src/toolchain/schemas/ast.td`; `make models` generates the Rust types of `src/toolchain/crates/osprey-ast`, and a committed copy that differs fails the build. The lowered program has no model yet. The expansion protocol's `Syntax` and `Declaration` ([EXPAND-PROTOCOL](ExpansionEngine.md#protocol-expand-protocol)) encode the same model.
- `[TARGET-STAGES-FRONT]` Parsing, expansion and checking do not know the emitter. They read the target only through its description ([TARGET-MODEL]) and its capabilities ([TARGET-CAPS]).
- `[TARGET-STAGES-EXPANDED]` Expansion is complete before lowering. No invocation, level-1 value or unexpanded macro reaches an emitter ([META-TARGET-BEFORE](../language/0056-Metaprogramming.md#targets-meta-target)).
- `[TARGET-STAGES-ONE]` Every construct has one lowering and one emission per emitter. A second selectable one is duplication and is not allowed.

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
- Multi-shot continuations are not a capability. Every target has them ([EFFECTS-INV-MULTISHOT-PORTABLE](../../plans/algebraic-effects-and-structured-concurrency.md)). Under the [target error model](../../plans/error-model.md), `control abort -> never` (and `try`) lower without capturing a continuation on every target ([`abort_needs_no_continuation`](../../research/error-model-evidence/SpecConsistencyProofs.lean)); only a `once` control operation outside every `many` region needs the one-shot capability (shipped wasm32 and mobile targets still require it for `abort` outside `many` until Draft 7 lands).

## Lowered program [TARGET-LOWERED]

The lowered program is the only program an emitter reads.

- It makes explicit what the emitter must not decide: closure conversion, ADT layout, the effect operation table, fiber and channel operations, resumable regions, the calling convention of each function, which calls are tail calls, memory operations (retain, release, roots) and every runtime import.
- `[TARGET-LOWERED-STRUCTURED]` Control flow stays structured: blocks, branches, loops and matches, never arbitrary jumps.
- `[TARGET-LOWERED-NEUTRAL]` It names no output language. Differences between platforms reach it only as fields of the target description, such as pointer width.
- `[TARGET-LOWERED-ORIGIN]` Every node keeps its origin: the source span and the chain of invocations that produced it ([META-KERNEL-ORIGIN](../language/0056-Metaprogramming.md#kernel-meta-kernel)).

## Emitter contract [TARGET-EMIT]

An emitter turns a lowered program and a target description into output units.

- `[TARGET-EMIT-INPUT]` It reads nothing else: no source text, no AST, no environment variable that changes the output.
- `[TARGET-EMIT-DETERMINISTIC]` The same input gives the same bytes on every host.
- `[TARGET-EMIT-EXPLICIT]` Every failure is a typed error. An emitter never panics, aborts or exits ([FAILURE-EXPLICIT]).
- `[TARGET-EMIT-REGION]` Output is made of **units**. A unit is the output of one function, or of one expression taken as a function of its free variables. It has one entry and one exit, a declared list of inputs and one result. A unit never depends on the internal names, registers or stack state of another unit.
- `[TARGET-EMIT-BOUNDARY]` Each emitter publishes how every Osprey type is represented at a unit boundary. Host ABIs, debuggers and output hooks read that one description.
- `[TARGET-EMIT-MAP]` The emitter returns a map from each unit to its origin and to its place in the output. Debug information, coverage, profiles and hooks use it.
- `[TARGET-EMIT-PROOF]` Every emitter in this repository has a proof coverage figure and a floor, and one without them fails CI ([PROOF-COVERAGE-EMITTER](../tooling/ProofCoverage.md#emitters-and-targets-proof-coverage-emitter)).
- `[TARGET-EMIT-STEPS]` What runs after emission is the target's list of steps. A step that is a separate program is found at build time; a missing optional step is a warning that names the step and the remedy, and a missing required step is an error.

## Adding a target [TARGET-ADD]

- A target with an existing emitter is one row in the table, a runtime build, a manifest of the corpus programs it rejects and a CI row.
- A target with a new output language adds one emitter that meets [TARGET-EMIT]. JavaScript, .NET, a small native code generator and GPU kernel languages enter this way; GPU kernels enter at the kernel seam ([GPU-KERNEL-EXTRACT](../runtime/0034-GPUComputation.md)).
- `[TARGET-ADD-CLOSED]` Adding a target changes no file in the parser, the checker, the expander or the lowering. A test fails if it does.
- `[TARGET-ADD-GOLDEN]` Every target whose artifact runs prints the same bytes as the native goldens for every program it accepts. A target whose artifact is analysed, not run, has its own corpus check ([SYMEX-CORPUS](../tooling/SymbolicExecution.md)).

## Targets outside this repository [TARGET-EXTERNAL]

Not started. A package adds a target without a fork, as a package adds a macro ([EXPAND](ExpansionEngine.md)) or a type discipline ([TYPES-DISCIPLINE-PROTOCOL](../language/0050-TypeDisciplines.md#checker-protocol-types-discipline-protocol)). The flavors, the canonical AST, the checker and the lowering are not extension points.

- `[TARGET-EXTERNAL-DATA]` A project or package declares a whole row in its manifest under `[target.<name>]`. A row that uses an emitter and steps the toolchain ships needs no code: a new platform is data, a runtime build and its corpus manifest.
- `[TARGET-EXTERNAL-EMITTER]` A package may ship an emitter or a step as a program. It receives the lowered program and the target description and returns output units and their map ([TARGET-EMIT-MAP]), in messages generated from the typeDiagram models and framed as tdbin. It runs under the expansion engine's runner and its rules: a persistent worker or WebAssembly in the built-in engine, sandboxed, with a deadline, identified by content hash in the lock file ([EXPAND-SHARED](ExpansionEngine.md#shared-infrastructure-expand-shared), [EXPAND-SANDBOX](ExpansionEngine.md#sandbox-expand-sandbox)).
- `[TARGET-EXTERNAL-VERSION]` The lowered-program model has a version. An emitter built for another version is refused with a diagnostic that names both.
- `[TARGET-EXTERNAL-NAMED]` A dependency's target, emitter or step is used only when the root project names that package in its target profile. A name that collides with a shipped row is an error.
- `[TARGET-EXTERNAL-CONTRACT]` An external emitter meets [TARGET-EMIT]. The toolchain ships the conformance run that checks it from outside: the same bytes twice and on two hosts, the unit boundary, and the native goldens for every program the target accepts.
- `[TARGET-EXTERNAL-PROOF]` This repository's floors cover the emitters in it. An external emitter that ships a translator to Lean gets a figure and a floor in its own repository from the same tooling. One that does not is reported on every build as `note: the output of emitter '<name>' is not verified by Osprey.` and in the build's evidence.
- `[TARGET-EXTERNAL-SAFE]` Using an external emitter is not unsafe mode. The browser compiler runs only emitters delivered as WebAssembly.

## Target profiles [TARGET-PROFILE]

A project may name its own target in `osprey.toml` as `[target.<name>]`. A profile names a row of the table as its base, or declares a whole row ([TARGET-EXTERNAL-DATA]), and may set: the packages whose targets, emitters and steps are permitted ([TARGET-EXTERNAL-NAMED]), the module of effect substitutions for that target ([META-EFFECTS-LOCAL-SELECT](../language/0056-Metaprogramming.md#locality-meta-effects-local)), whether optional steps run, and the packages whose output hooks are permitted ([TARGET-HOOK-PACKAGES]). A profile cannot turn on unsafe mode.

## Unsafe mode [TARGET-UNSAFE]

Unsafe mode is a mode of the compiler, not of the language. It exists only for output hooks.

- `[TARGET-UNSAFE-FLAG]` Only the `--unsafe` flag on the compiler command turns it on. No environment variable, manifest key, target profile, source pragma or package can.
- `[TARGET-UNSAFE-SANDBOX]` `--unsafe` with `--sandbox` is an error ([SECURITY-UNSAFE](0016-SecurityAndSandboxing.md#unsafe-mode-security-unsafe)). The browser compiler and the playground have no unsafe mode.
- `[TARGET-UNSAFE-SAID]` An unsafe build says so on every run: one line with the number of hooks applied. A safe build of a program that contains hooks prints one warning: `warning: 3 output hooks were not applied because this build is safe. Pass --unsafe to apply them.`
- `[TARGET-UNSAFE-KEY]` The mode and the content hash of every applied hook are part of every cache key and of the build's evidence.

## Output hooks [TARGET-HOOK]

Not started. The rules are fixed now so the lowered program and every emitter leave room for them.

An output hook replaces the output of one unit with output the programmer wrote.

- `[TARGET-HOOK-SITE]` A hook is attached to one function, or to one expression or block: a single line of Osprey can be directed. It uses the declaration attribute and block shapes the grammar already has ([META-SYNTAX-SHAPES](../language/0056-Metaprogramming.md#syntax-macros-meta-syntax)). The one new construct is the word `unsafe`, required at the site so a reader sees it. The spelling is fixed per flavor in [the metaprogramming plan](../../plans/compile-time-metaprogramming.md#surface-syntax).
- `[TARGET-HOOK-OUTLINE]` A hook on an expression means the same as moving that expression into a function whose parameters are its free variables, in order of first use, and hooking that function.
- `[TARGET-HOOK-BODY]` The Osprey body stays and is the meaning of the code. Callers are checked against its signature and effect row. A safe build compiles the body. Compile-time evaluation always runs the body, never the hook.
- `[TARGET-HOOK-EMITTER]` A hook names one emitter. A target with another emitter compiles the body. A site may carry at most one hook per emitter.
- `[TARGET-HOOK-FORM]` The replacement has type `Output<E>` for emitter `E`. It is written as a delimited literal in the emitter's text form (LLVM IR, or WebAssembly text), or built by a level-1 function, which may ask for the target ([META-TARGET-REFLECT](../language/0056-Metaprogramming.md#targets-meta-target)).
- `[TARGET-HOOK-CHECK]` A hook is still checked. Its output must parse, must have the unit's boundary ([TARGET-EMIT-BOUNDARY]) and must pass the emitter's own verifier. A failure is a compile error at the hook.
- `[TARGET-HOOK-FORFEIT]` For the replaced unit only, Osprey no longer guarantees memory safety, the memory mode's invariants, [FAILURE-EXPLICIT], agreement with compile-time evaluation or any proof. A proof about the function is a proof about its body.
- `[TARGET-HOOK-RECORD]` Every applied hook is listed in the build's evidence with its package, site, emitter and content hash. Proof coverage reports a hooked function as *output not verified*, never as verified.
- `[TARGET-HOOK-PACKAGES]` A package that contains hooks says so in its manifest. A dependency's hooks are applied only when the root project names that package in its target profile; `--unsafe` alone applies the root project's hooks only.
- `[TARGET-HOOK-KERNEL]` Among the metaprogramming kernel rules, a hook gives up recheck and hygiene for its unit and keeps the rest ([META-TARGET-HOOK](../language/0056-Metaprogramming.md#targets-meta-target)).

## Verification [TARGET-VERIFY]

- The table drives the tests: every target in it has a corpus run ([TARGET-ADD-GOLDEN]), and a target without one fails CI.
- An external emitter that breaks a rule of [TARGET-EXTERNAL] is refused with its diagnostic: an unlisted binary, a package the root did not name, a model version mismatch, output that differs between two runs.
- Moving the existing targets onto this contract changes no output byte.
- The lowering's origin map, the unit boundary rule and the width rules are stated and checked with Osprey's proof kernel.
- Every hook has a differential test: the program built safe and built unsafe prints the same bytes.
- An attack suite covers unsafe mode: `--unsafe` with `--sandbox`, a hook in a dependency the root did not name, a hook whose output fails the verifier and a hook that names another unit's internals. Each is refused with its diagnostic.
