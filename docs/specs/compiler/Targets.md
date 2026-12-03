# Targets [TARGET]

Status: specified, not built. Delivery is tracked in [plan 0055](../../plans/0055-targets.md#target-model-and-emitters-target-plan). The choice of toolkits is argued in the [backend toolkit research](../../research/backend-toolkits/README.md).

A **target** is everything that decides what a compiled program is: where it runs, what file is produced and which output language the compiler writes. This document is the one contract every target meets. Each target's own rules stay in its own document ([WebAssembly](0022-WebAssemblyTarget.md), [iOS](iOSCodegen.md), [Android](AndroidCodegen.md), [embedded](EmbeddedTargets.md), [KLEE](KleeCodegen.md)).

## Why [TARGET-AIM]

Today a target is a string. Three separate `Target` enums, the usage text and the capability checks each match on that string, and one emitter writes LLVM IR for all of them. A second emitter cannot be added without copying those matches. This contract makes a target a value and an emitter a replaceable part, so the next target is data plus, at most, one new emitter.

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

- `[TARGET-STAGES-FLAVOR]` Each flavor parses its source to its own concrete syntax tree (CST) and lowers that to the one canonical AST ([FLAVOR-BOUNDARY](../language/0023-LanguageFlavors.md#canonical-ast-boundary)). Everything after the canonical AST is the same for every flavor, so no target or emitter knows which flavor a program was written in, and a new flavor needs no work per target.
- `[TARGET-STAGES-MODELS]` The two trees that cross a stage boundary, the canonical AST and the lowered program, are each declared in one typeDiagram model with their code generated from it. The canonical AST's model is `src/toolchain/schemas/ast.td`; `make ast-model` generates the Rust types of `src/toolchain/crates/osprey-ast` from it, and a committed copy that differs from the generated one fails the build. The lowered program has no model yet ([plan 0055](../../plans/0055-targets.md#target-model-and-emitters-target-plan)). The expansion protocol's `Syntax` and `Declaration` ([EXPAND-PROTOCOL](ExpansionEngine.md#protocol-expand-protocol)) are encodings of that same model, not a second description.
- `[TARGET-STAGES-FRONT]` Parsing, expansion and checking do not know the emitter. They read the target only through its description ([TARGET-MODEL]) and its capabilities ([TARGET-CAPS]).
- `[TARGET-STAGES-EXPANDED]` Expansion is complete before lowering. No invocation, level-1 value or unexpanded macro reaches an emitter ([META-TARGET-BEFORE](../language/0056-Metaprogramming.md#targets-meta-target)).
- `[TARGET-STAGES-ONE]` Every construct has one lowering to the lowered program, and one emission per emitter. A second selectable lowering of the same construct in the same emitter is duplication and is not allowed.

## Target description [TARGET-MODEL]

The model is declared in typeDiagram and its code is generated. It is the shape, not the final field list.

```typeDiagram
typeDiagram
alias Capability = String
union Emitter { Llvm {} Wasm {} }
union Artifact { Executable {} HostArchive {} WasmModule {} PythonLibrary {} }
union Step { Clang {} Lld {} WasmLd {} WasmOpt {} }
union Memory { Gc {} Arc {} Ownership {} }
type Platform { triple: String pointerBits: Int }
type Target { name: String platform: Platform emitter: Emitter artifact: Artifact steps: List<Step> memory: List<Memory> capabilities: List<Capability> runtime: String }
```

- `[TARGET-MODEL-AXES]` The axes are independent. Two targets may share a platform and differ only in emitter, as `wasm32` and `wasm32-direct` do.
- `[TARGET-MODEL-TABLE]` One table of `Target` values is the only list of targets. The `--target` parser, the usage text, every diagnostic that names a target and the documentation are produced from it.
- `[TARGET-MODEL-NAMES]` `--target=<name>` selects one row. The names that exist today keep their meaning: `native`, `wasm32`, `ios`, `ios-sim`, `macos`, `android-arm64`, `android-x64`, `linux-x64`, `linux-arm64`, `windows-x64` and `python`. All use the LLVM emitter. `wasm32-direct` is added ([WASM-TARGET-DIRECT](0022-WebAssemblyTarget.md#direct-emitter-wasm-target-direct)).

## Capabilities [TARGET-CAPS]

- A capability is a named facility a program may need: fibers, sockets, files, processes, terminal, foreign calls, one-shot continuations, GPU kernels.
- The checker collects the capabilities a program needs. A target that lacks one rejects the program before lowering, with an error that names the feature and the target. This is the existing rule ([WASM-TARGET-CAPABILITIES](0022-WebAssemblyTarget.md#target-capability-checking-wasm-target-capabilities)), read from the target's row, not from a match on its name.
- Multi-shot continuations are not a capability. Every target has them ([EFFECTS-INV-MULTISHOT-PORTABLE](../../plans/0016-algebraic-effects-and-handlers.md)).

## Lowered program [TARGET-LOWERED]

The lowered program is the only input an emitter reads. It is declared in typeDiagram.

- It makes explicit what the emitter must not decide: closure conversion, ADT layout, the effect operation table, fiber and channel operations, resumable regions, the calling convention of each function, memory operations (retain, release, roots) and every runtime import.
- `[TARGET-LOWERED-STRUCTURED]` Control flow stays structured: blocks, branches, loops and matches, never arbitrary jumps. An emitter for a structured language needs no control-flow recovery; an emitter for a graph language builds its graph.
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
- `[TARGET-EMIT-PROOF]` Every emitter has a proof coverage figure and a floor, computed by the proof tooling from the target table and the emitter's map ([PROOF-COVERAGE-EMITTER](../tooling/ProofCoverage.md#emitters-and-targets-proof-coverage-emitter)). An emitter without a translator to Lean, a figure and a floor fails CI. A new emitter's floor is at least the lowest floor of the emitters that already exist, and floors only rise.
- `[TARGET-EMIT-STEPS]` What runs after emission is the target's list of steps. A step that is a separate program is found at build time; a missing optional step is a warning that names the step and the remedy, and a missing required step is an error.

## Adding a target [TARGET-ADD]

- A target with an existing emitter is one row in the table, a runtime build, a manifest of the corpus programs it rejects and a CI row.
- A target with a new output language adds one emitter that meets [TARGET-EMIT], with its translator to Lean and its proof floor ([TARGET-EMIT-PROOF]). JavaScript, .NET, a small native code generator and GPU kernel languages enter this way; GPU kernels enter at the kernel seam ([GPU-KERNEL-EXTRACT](../runtime/0034-GPUComputation.md)).
- `[TARGET-ADD-CLOSED]` Adding a target changes no file in the parser, the checker, the expander or the lowering. A test fails if it does.
- `[TARGET-ADD-GOLDEN]` Every target prints the same bytes as the native goldens for every program it accepts.

## Target profiles [TARGET-PROFILE]

A project may name its own target in `osprey.toml` as `[target.<name>]`. A profile names a row of the table as its base and may set: the module of effect substitutions for that target ([META-EFFECTS-LOCAL-SELECT](../language/0056-Metaprogramming.md#locality-meta-effects-local)), whether optional steps run, and the packages whose output hooks are permitted ([TARGET-HOOK-PACKAGES]). A profile cannot turn on unsafe mode.

## Unsafe mode [TARGET-UNSAFE]

Unsafe mode is a mode of the compiler, not of the language. It exists for one purpose: output hooks.

- `[TARGET-UNSAFE-FLAG]` Only the `--unsafe` flag on the compiler command turns it on. No environment variable, manifest key, target profile, source pragma or package can.
- `[TARGET-UNSAFE-SANDBOX]` `--unsafe` with `--sandbox` is an error ([SECURITY-UNSAFE](0016-SecurityAndSandboxing.md#unsafe-mode-security-unsafe)). The browser compiler and the playground have no unsafe mode.
- `[TARGET-UNSAFE-SAID]` An unsafe build says so on every run: one line with the number of hooks applied. A safe build of a program that contains hooks prints one warning: `warning: 3 output hooks were not applied because this build is safe. Pass --unsafe to apply them.`
- `[TARGET-UNSAFE-KEY]` The mode and the content hash of every applied hook are part of every cache key and of the build's evidence.

## Output hooks [TARGET-HOOK]

Not started, and not the current focus. The rules below are fixed now so that the lowered program and every emitter leave room for them.

An output hook replaces the output of one unit with output the programmer wrote, for extreme performance work.

- `[TARGET-HOOK-SITE]` A hook is attached to one function, or to one expression or block: a single line of Osprey can be directed. It uses the declaration attribute and block shapes the grammar already has ([META-SYNTAX-SHAPES](../language/0056-Metaprogramming.md#syntax-macros-meta-syntax)). The one new construct is the word `unsafe`, required at the site so a reader sees it. The spelling is fixed per flavor in [plan 0062](../../plans/0062-metaprogramming.md#surface-syntax).
- `[TARGET-HOOK-OUTLINE]` A hook on an expression means the same as moving that expression into a function whose parameters are its free variables, in order of first use, and hooking that function. There is one mechanism.
- `[TARGET-HOOK-BODY]` The Osprey body stays and is the meaning of the code. Callers are checked against its signature and effect row. A safe build compiles the body. Compile-time evaluation always runs the body, never the hook.
- `[TARGET-HOOK-EMITTER]` A hook names one emitter. A target with another emitter compiles the body. A site may carry at most one hook per emitter.
- `[TARGET-HOOK-FORM]` The replacement has type `Output<E>` for emitter `E`. It is written as a delimited literal in the emitter's text form (LLVM IR, or WebAssembly text), or built by a level-1 function, which may ask for the target ([META-TARGET-REFLECT](../language/0056-Metaprogramming.md#targets-meta-target)).
- `[TARGET-HOOK-CHECK]` A hook is still checked. Its output must parse, must have the unit's boundary ([TARGET-EMIT-BOUNDARY]) and must pass the emitter's own verifier. A failure is a compile error at the hook.
- `[TARGET-HOOK-FORFEIT]` For the replaced unit only, Osprey no longer guarantees memory safety, the memory mode's invariants, [FAILURE-EXPLICIT], agreement with compile-time evaluation or any proof. A proof about the function is a proof about its body.
- `[TARGET-HOOK-RECORD]` Every applied hook is listed in the build's evidence with its package, site, emitter and content hash. Proof coverage reports a hooked function as *output not verified*, never as verified.
- `[TARGET-HOOK-PACKAGES]` A package that contains hooks says so in its manifest. A dependency's hooks are applied only when the root project names that package in its target profile; `--unsafe` alone applies the root project's hooks only.
- `[TARGET-HOOK-KERNEL]` Among the metaprogramming kernel rules, a hook gives up recheck and hygiene for its unit and keeps the rest ([META-TARGET-HOOK](../language/0056-Metaprogramming.md#targets-meta-target)).

## Verification [TARGET-VERIFY]

- The table drives the tests: every target in it has a corpus run against the native goldens, and a target without one fails CI.
- Moving the existing targets onto this contract changes no output byte.
- The lowering's origin map, the unit boundary rule and the width rules are stated and checked with Osprey's proof kernel.
- Proof coverage of emitted code is measured and ratcheted per emitter ([TARGET-EMIT-PROOF]).
- Every hook has a differential test: the program built safe and built unsafe prints the same bytes.
- An attack suite covers unsafe mode: `--unsafe` with `--sandbox`, a hook in a dependency the root did not name, a hook whose output fails the verifier and a hook that names another unit's internals. Each is refused with its diagnostic.
