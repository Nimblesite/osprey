# Backend toolkits after LLVM: an opinion [BACKEND-TOOLKIT]

This is a decision document, not a survey. It builds nothing ([stabilization mode](../../../AGENTS.md)). It feeds the backend split in [plan 0055](../../plans/0055-targets.md) and the [WebAssembly target](../../specs/compiler/0022-WebAssemblyTarget.md).

Every quotation was copied from the linked page on 2026-12-04. Statements without a quotation are this document's own judgment and are worded as such.

## Verdict [BACKEND-TOOLKIT-VERDICT]

**Do not adopt QBE. Do not adopt Cranelift as Osprey's code generator. Emit WebAssembly directly from Rust, and run it with a WebAssembly engine built into the `osprey` binary. Keep LLVM for release builds and for embedded devices.**

The question "QBE or Cranelift?" assumes the second backend should produce machine code. For Osprey's goals it should not. Three of the goals (browser compiler, script runner, install anywhere) are the same goal: *produce a program with no other tool on the machine*. Only one output format runs unchanged in a browser, on a laptop and on a Raspberry Pi, and that format is WebAssembly.

| Tier | Toolkit | What it is for |
| --- | --- | --- |
| Zero-install (new) | Direct wasm emission with [`wasm-encoder`](https://github.com/bytecodealliance/wasm-tools/tree/main/crates/wasm-encoder), run by the browser or by [Wasmtime](https://wasmtime.dev/) inside `osprey` | Browser compiler, `osprey script.osp`, first-run experience |
| Optimised (today) | LLVM through clang | Release executables, real-time audio, bare metal, and wasm32 through `wasm-ld` |

Cranelift still ships in this design, but as a part of Wasmtime that Osprey never programs against. QBE has no place in it.

## What Osprey has today [BACKEND-TOOLKIT-TODAY]

- `osprey-codegen` is about 35,000 lines of Rust that write textual LLVM IR. `osprey-cli` then runs `clang` ([native.rs](../../../src/toolchain/crates/osprey-cli/src/native.rs)). A user without clang cannot run a program.
- The C runtime is about 47,500 lines. Any backend must link to it or call into it.
- The wasm32 target reuses the same IR and needs clang, `wasm-ld` and wasi-libc ([WASM-TARGET](../../specs/compiler/0022-WebAssemblyTarget.md)).
- The playground is a hosted server that runs clang in a container for every request ([webcompiler](../../../src/toolchain/webcompiler/README.md)). That is a standing cloud bill and an attack surface.
- Multi-shot continuations are already backend-independent: "The captured remainder is an ordinary heap value (continuation-passing frames or closures) that any backend can call again" ([EFFECTS-INV-MULTISHOT-PORTABLE](../../plans/0016-algebraic-effects-and-handlers.md)).

## Scorecard [BACKEND-TOOLKIT-SCORE]

| Concern | QBE | Cranelift as codegen | Direct wasm + engine |
| --- | --- | --- | --- |
| Multi-shot effect continuations | Works, no tail calls | Works, has tail calls | Works, tail calls are in the standard |
| Wasm target | None | None, requested since 2021 | It is the target |
| Small, installs anywhere | Needs an assembler and a linker | Needs a linker for executables | One binary, nothing else |
| Runs as a wasm library in a browser | Pointless: emits assembly text | Compiles, but emits code a browser cannot run | Yes |
| IR an AI can read and write | Best to read | Worst documented, API moves | A W3C standard with a validator |
| Types that make illegal states unrepresentable | Four base types | Integers and floats only | Typed references, structs, validation |
| Memory safety record | Hobby C, no sandbox | Rust, two escape CVEs, verified in part | Sandbox by specification |
| Embedded devices | 64-bit only | 64-bit only | Interpreters down to microcontrollers |
| Formal verification | Nothing to build on | Partial, in progress | Mechanised semantics exist |

## QBE: wrong tool [BACKEND-TOOLKIT-QBE]

QBE is the most pleasant IR here and the worst fit.

**It does not remove the toolchain.** QBE writes assembly text and stops. Its own getting-started line is:

> "Copy the example in a file, then compile it with `qbe -o out.s file.ssa && cc out.s`." ([QBE home](https://c9x.me/compile/))

`cc` is the dependency Osprey is trying to delete. A user still needs an assembler and a linker, which on macOS means the Xcode tools and on Windows means a separate install. QBE trades "install clang" for "install clang".

**It has no wasm target and no browser story.** The project lists its targets as:

> "The current version of QBE can target amd64 (linux and osx), arm64, and riscv64." ([QBE home](https://c9x.me/compile/))

Version 1.3 (June 2026) added Windows: "It adds a backend for the Windows x64 ABI" ([LWN](https://lwn.net/Articles/1080519/)). There is no WebAssembly output, and compiling QBE itself to wasm would give a browser page that prints x86 assembly.

**Its author says it is not for this.**

> "QBE is for amateur language designers. It does not address all the problems faced when conceiving an industry-grade language." ([QBE vs LLVM](https://c9x.me/compile/doc/llvm.html))

> "The C codebase of QBE is intended to remain hobby-scale and pleasant to hack on." ([QBE home](https://c9x.me/compile/))

**Its type system is the opposite of what Osprey wants.** QBE has four base types (`w`, `l`, `s`, `d`), and:

> "aggregate types are not first-class citizens of the IL." ([QBE IL reference](https://c9x.me/compile/doc/il.html))

The author concedes the cost himself:

> "Because QBE makes a much lighter use of types, the IL is more readable and shorter. It can of course be argued back that the correctness of QBE is jeopardized" ([QBE vs LLVM](https://c9x.me/compile/doc/llvm.html))

**Other gaps.** The IL reference has no tail-call instruction, which continuation-passing code wants. LWN reports "A major unresolved limitation is the lack of native source-level debugging-information generation". It is C99 with no sandbox around it, in a project whose first rule is memory safety.

QBE's one real advantage, a small readable IL, is matched by wasm text format, which is also a standard.

## Cranelift: good engine, wrong layer [BACKEND-TOOLKIT-CRANELIFT]

Cranelift is serious engineering and Osprey should ship it. Osprey should not generate Cranelift IR.

**It cannot reach the browser.** Cranelift turns IR "into executable machine code" ([README](https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/README.md)). The request to make it emit wasm has been open since January 2021 and still says:

> "Add a Cranelift backend that compiles to Webassembly. … This would allow a compiler to run in the browser and compile code to run in the browser. … No plan yet" ([wasmtime issue 2566](https://github.com/bytecodealliance/wasmtime/issues/2566))

Cranelift does compile to wasm, to no benefit here:

> "Wasmtime-compiled-to-wasm can itself compile wasm but cannot execute wasm." ([Wasmtime tiers](https://docs.wasmtime.dev/stability-tiers.html))

So a Cranelift backend means two new backends: Cranelift for the desktop and something else for the browser. Two code generators for one goal is duplication, and duplication is a bug.

**It does not reach small devices.**

> "Cranelift supports x86_64, aarch64, s390x, and riscv64. No 32-bit platform is currently supported." ([Wasmtime platform support](https://docs.wasmtime.dev/stability-platform-support.html))

The request for 32-bit ARM has been open since January 2020 ([wasmtime issue 1173](https://github.com/bytecodealliance/wasmtime/issues/1173)). It also "requires a host operating system which supports creating executable memory pages on-the-fly" (same page), which rules out iOS and most microcontrollers.

**Its IR is too low for Osprey's types.**

> "Cranelift has no aggregate types." and "Addresses are represented as integers---There are no Cranelift pointer types." ([Cranelift compared to LLVM](https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/docs/compare-llvm.md))

A sum type becomes loose integers and offsets, with nothing checking them.

**Running the C runtime beside JIT code is unsandboxed.** A Cranelift script runner would call 47,500 lines of C in the compiler's own process. A wasm script runner puts that C behind a sandbox wall.

**What Cranelift gets right, and why Osprey should take it through Wasmtime.** Its security record is the best of any code generator here, and it is honest about it:

> "We have had two sandbox-escape-capable miscompilation CVEs since Cranelift development began in 2016." ([cranelift.dev](https://cranelift.dev/))

> "unlike most optimizing compilers, our IR does not have undefined behavior, by design." ([cranelift.dev](https://cranelift.dev/))

Those properties arrive for free when Osprey emits wasm and Wasmtime compiles it. Osprey gets Cranelift's speed and hardening without owning a line of Cranelift IR.

## Direct WebAssembly: the right answer [BACKEND-TOOLKIT-WASM]

### Multi-shot continuations

No toolkit gives Osprey multi-shot continuations, and Osprey does not need one to. The WebAssembly stack-switching proposal is one-shot only:

> "Continuations in the current proposal are single-shot (aka linear), meaning that they should be invoked exactly once. … none of our critical use-cases requires multi-shot continuations." ([stack-switching explainer](https://github.com/WebAssembly/stack-switching/blob/main/proposals/stack-switching/Explainer.md))

Osprey's choice to write `many` as heap closures is therefore correct and permanent. Koka reaches the same place by the same route: "Together with evidence passing, this lets Koka compile directly to C code without needing a garbage collector or runtime system" ([Koka readme](https://github.com/koka-lang/koka)). What closure-based continuations want from a backend is indirect calls and guaranteed tail calls. Wasm 3.0 has both in the standard:

> "Wasm tail calls are fully general and work for callees both selected statically (by function index) and dynamically (by reference or table)." (Andreas Rossberg, [Wasm 3.0 Completed](https://webassembly.org/news/2025-09-17-wasm-3.0/))

Tail calls ship in Chrome 112, Firefox 121, Safari 18.2 and Wasmtime ([feature table](https://webassembly.org/features/)). A `once` continuation on wasm32 still waits for stack switching (phase 3, [proposals](https://github.com/WebAssembly/proposals)). No backend choice changes that.

### Small and installable

`wasm-encoder` is "A WebAssembly encoder for Rust" ([README](https://github.com/bytecodealliance/wasm-tools/tree/main/crates/wasm-encoder)): a pure Rust crate that writes bytes. It has no C++, no system library and no external program, so it compiles into `osprey` and into a browser build of `osprey` alike. The C runtime is compiled to wasm once, when Osprey itself is released, and shipped inside the binary. The user installs one file.

Zig is leaving LLVM for the same reasons, in Andrew Kelley's words. This is precedent only: Osprey uses no Zig component.

> "The Zig compiler binary goes from about 150 MiB to 5 MiB." and "We stop dealing with annoying problems introduced by Linux distributions and package managers such as Homebrew related to LLVM, Clang, and LLD." ([zig issue 16270](https://github.com/ziglang/zig/issues/16270))

### Types

Wasm is the only candidate whose type system grew toward Osprey's:

> "Reference types can now describe the exact shape of the referenced heap value, avoiding additional runtime checks that would otherwise be needed to ensure safety." (Rossberg, [Wasm 3.0 Completed](https://webassembly.org/news/2025-09-17-wasm-3.0/))

> "a compiler targeting Wasm can declare the memory layout of its runtime data structures in terms of struct and array types, plus unboxed tagged integers" (same)

Every module is validated before it runs, so a badly typed program from the emitter is rejected at load, in the test suite, with a precise message. QBE and Cranelift both accept an integer where a pointer was meant. Osprey's first wasm emitter would keep today's linear-memory layout and the ARC runtime; typed structs are a later step, not a prerequisite.

### Memory safety

The specification states the property Osprey ranks first:

> "Safe: code is validated and executes in a memory-safe, sandboxed environment preventing data corruption or security breaches." ([WebAssembly core specification](https://webassembly.github.io/spec/core/intro/introduction.html))

> "There is no undefined behavior." and "The callstack is inaccessible. … which makes traditional stack-smashing attacks targeting return addresses impossible." ([Wasmtime security](https://docs.wasmtime.dev/security.html))

A memory bug in Osprey's C runtime then corrupts a sandbox, not the user's machine. The engine is Rust for a stated reason: "Google, Microsoft, and Mozilla have each independently found that around 70% of security bugs in their browsers were memory safety bugs" ([Bytecode Alliance](https://bytecodealliance.org/articles/security-and-correctness-in-wasmtime)).

### Formal verification

Osprey's invariant is that anything that can be verified must be. Wasm is the only target here designed for that:

> "Well-defined: fully and precisely defines valid programs and their behavior in a way that is easy to reason about informally and formally." ([WebAssembly core specification](https://webassembly.github.io/spec/core/intro/introduction.html))

A machine-checked formalisation exists and lists "Type safety results for Wasm typing system" ([WasmCert](https://github.com/WasmCert/WasmCert-Coq)). A Lean model of the wasm subset Osprey emits is a tractable project. A Lean model of LLVM IR, QBE IL or Cranelift IR is not one this project should start.

### An IR an AI can work with

Wasm is a published standard with a text format, a reference interpreter and an in-process validator. QBE's IL is as readable, but it is documented on one page and checked by nothing. Cranelift's IR is documented mostly by its source and changes with Wasmtime's monthly releases.

## Embedded devices [BACKEND-TOOLKIT-EMBEDDED]

Osprey's embedded targets are a Raspberry Pi 5 under Linux first, then bare-metal `aarch64-none-elf` and `thumbv7em-none-eabihf` ([TARGET-EMBEDDED](../../specs/compiler/EmbeddedTargets.md)), with a 1.33 ms audio deadline.

**For device firmware, LLVM stays, and nothing else is close.** QBE and Cranelift have no 32-bit ARM backend at all, and the embedded spec relies on Clang's `nonblocking` effect and RealtimeSanitizer, which exist nowhere else. Replacing LLVM here would be a regression in speed and in checking.

**For scripts and tools on a device, wasm reaches further than any native code generator:**

- Raspberry Pi 4 and 5 (64-bit Linux): Wasmtime with Cranelift, a tier 2 target ([tiers](https://docs.wasmtime.dev/stability-tiers.html)).
- 32-bit Pi boards and other small Linux devices: Wasmtime's interpreter. "to execute Pulley on a 32-bit ARM platform you'd use the target `pulley32`", with the stated cost that "it will never be as fast as native Cranelift backends" ([platform support](https://docs.wasmtime.dev/stability-platform-support.html)).
- Microcontrollers: a Wasmtime embedding "runs with 256k RAM and ~300k flash" ([minimal builds](https://docs.wasmtime.dev/examples-minimal.html)); Wasmi is "an efficient and lightweight WebAssembly interpreter with a focus on constrained and embedded systems" ([Wasmi](https://github.com/wasmi-labs/wasmi)); wasm3 needs "~64Kb for code and ~10Kb RAM" ([wasm3](https://github.com/wasm3/wasm3)).

An interpreter will not meet an audio deadline. Interpreted wasm on a device is for control code, configuration and tools. The audio engine is LLVM.

## Emitter and optimiser facts [BACKEND-TOOLKIT-OPTIMISER]

Checked on 2026-12-04 against the linked pages.

**`wasm-encoder` is only a writer.** It is "A WebAssembly encoder for Rust" ([README](https://github.com/bytecodealliance/wasm-tools/tree/main/crates/wasm-encoder)), a pure Rust crate from the Bytecode Alliance. The compiler calls methods such as `local_get(0)` and `i32_add()` and gets the bytes of a `.wasm` file back. It has no optimiser, no register allocator and no linker. Osprey's compiler does all the lowering and hands it final instructions.

**An optimiser exists: Binaryen's `wasm-opt`.** Binaryen is "a compiler and toolchain infrastructure library for WebAssembly, written in C++" whose optimiser aims "to make Binaryen powerful enough to be used as a compiler backend by itself" ([README](https://github.com/WebAssembly/binaryen)). The same page lists Emscripten, `wasm-pack` (Rust), Kotlin and Dart as toolchains that run `wasm-opt`. It reads a `.wasm` file and writes a smaller, faster one.

**It is a download, not a build.**

- [GitHub Releases](https://github.com/WebAssembly/binaryen/releases): release `version_134.a` (2026-12-03) has one archive per platform, each with a `.sha256` file: x86-64 and ARM64 for Linux, macOS and Windows.
- The archives hold the whole tool set, not only `wasm-opt`, and their sizes differ widely: about 7 to 8 MB for macOS and about 116 to 124 MB for Linux and Windows.
- Homebrew: `brew install binaryen` (formula at version 133).
- npm: the `binaryen` package (132.0.0), described as "Browser & Node.js builds of Binaryen", installs a `wasm-opt` command. This is the build that also runs in a browser.

**The same download includes `wasm-merge`.** It joins wasm modules into one: "tools like wasm-merge, which perform “static linking” on two or more Wasm modules by merging them into one" (Rossberg, [Wasm 3.0 Completed](https://webassembly.org/news/2025-09-17-wasm-3.0/)). That is a second way to join a program to the runtime without `wasm-ld` ([BACKEND-TOOLKIT-COST] item 2).

**Wasmtime optimises again.** Cranelift compiles the wasm to machine code when the program runs, so an unoptimised module still gets a real code generator. An unoptimised module therefore still runs correctly; `wasm-opt` adds smaller files and faster code on top.

**Bundling rule.** The binary never goes into git ([REPO-NO-ARTIFACTS]). The release build downloads one pinned version, checks its `.sha256` and ships `wasm-opt` beside `osprey`. Because the Linux and Windows archives are large, the release should ship only the `wasm-opt` executable from the archive.

**No pure Rust equivalent.** This document found no mature wasm optimiser written in Rust. That is a judgment from the search, not a quotation.

## Others, briefly [BACKEND-TOOLKIT-OTHERS]

- **Binaryen**: the right *optional optimiser* for emitted wasm ([BACKEND-TOOLKIT-OPTIMISER]). It is the wrong emitter: it is a large C++ dependency where a small Rust crate does the job.
- **MIR**: "MIR project goal is to provide a basis to implement fast and lightweight JITs", with "absolutely no warranty that the code will work" beyond a short list of 64-bit platforms ([README](https://github.com/vnmakarov/mir)). It is C, has no wasm output and has one maintainer. No.
- **LLVM compiled to wasm**: it works and it is tens of megabytes of download before the first program runs. It defeats "small".

## Costs of the verdict [BACKEND-TOOLKIT-COST]

1. **A second emitter.** The typed program must lower to a target-neutral IR first; plan 0055 already requires that split. Without it, a wasm emitter duplicates 35,000 lines.
2. **Linking to the runtime without `wasm-ld`.** Either the program module imports the runtime module's functions and memory at instantiation, or Osprey writes a small static linker. Importing is less code and is this document's recommendation.
3. **Structured control flow.** Wasm has no arbitrary jumps. Lowering from Osprey's typed tree should keep control flow structured; that is an expectation to test, not a measured fact.
4. **Engine size.** Wasmtime with Cranelift adds megabytes to `osprey`. It is still far smaller than a clang install, and Wasmi is the fallback if size wins.
5. **Speed.** Wasm run by Cranelift is slower than LLVM `-O2`. Performance is not the first concern for scripts, and release builds keep LLVM.
6. **One golden.** The corpus must print the same bytes through the new emitter as through LLVM, under the existing byte-exact rule.

## Decisions for the plan [BACKEND-TOOLKIT-NEXT]

These decisions are now specified in [Targets](../../specs/compiler/Targets.md) and [the direct emitter](../../specs/compiler/0022-WebAssemblyTarget.md#direct-emitter-wasm-target-direct), and tracked in [plan 0055](../../plans/0055-targets.md#target-model-and-emitters-target-plan).

- **Two wasm targets, side by side ([BACKEND-TOOLKIT-NEXT-TWO-WASM]).** The existing wasm32 target keeps compiling through LLVM, clang and `wasm-ld`, unchanged. The direct emitter is an added target that produces wasm without LLVM. Neither replaces the other, and both must print the same bytes as the native goldens.
- **The small native backend is deferred ([BACKEND-TOOLKIT-NEXT-NATIVE-LATER]).** No QBE or Cranelift IR backend is planned now. Wasmtime already turns the emitted wasm into machine code. The question reopens only if a measured need appears.
- **`wasm-opt` is the default optimiser ([BACKEND-TOOLKIT-NEXT-OPT-DEFAULT]).** The direct wasm target runs `wasm-opt` on its output by default. Installing it is not required: when `wasm-opt` is not found, the compiler still writes the module and prints a prominent warning every time, never a silent fallback. Proposed wording, in the [diagnostic format](../../../AGENTS.md): `warning: 'wasm-opt' was not found, so this WebAssembly is NOT optimised. Install Binaryen to optimise it.`
- Record in plan 0055 that the target-neutral IR's second consumer is the direct wasm emitter.
- Replace the hosted playground compiler with the browser build once the emitter passes the corpus, and delete the server.
- Make `osprey file.osp` run through the embedded engine when clang is absent, and say so in one line of output.
- Leave the embedded targets on LLVM.
