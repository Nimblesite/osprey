# Writing about Osprey

This brief governs every word about Osprey: the homepage, README, videos, docs, talks and posts. Pair it with the [design system](../../src/toolchain/website/design_system.md).

## The answer

> **Osprey is uncompromising: safe, elegant and fast, all at once. Real apps already run on it, from phones and desktops to web servers and AI on the GPU.**

Second sentence, when there is room:

> **Write your logic once and the compiler checks all of it. Then plug in what it runs against: SwiftUI on a Mac or WinUI on Windows, the CPU or the GPU, a real disk or a test double.**

Every longer pitch expands these two sentences and never replaces them. The products are proof, not a boundary: never present them as the full list of what Osprey is for, and name only products that run today. Lead with things everyone knows (apps, websites, AI) in everyday words; specialist work such as the DAW, audio synthesis and proofs follows, never first. Push **uncompromising**, not breadth. "General purpose", "build anything" and "one language for everything" sound watered down; never lead with them. The breadth is evidence that nothing was traded away, not the pitch.

## Uncompromising

Osprey's design defers trade-offs to you instead of making them for you. Each choice has an option that goes all the way, and you can pick another:

- **Elegance:** the ML flavor is uncompromising on elegance. Prefer braces? Choose the Default flavor; it is the same language.
- **Memory safety:** pick how memory is managed. Tracing GC skips reference-count updates and reclaims memory in batches. Perceus ARC frees memory the moment it is no longer used, with no collector pauses. Compile-time ownership checks that each value has one owner. All three are designed to be memory safe ([memory models guide](https://ospreylang.dev/docs/memory/)). None is proven: say "tested".
- **Interop:** always uncompromising. C, Swift, Python and the platform UI toolkits are called directly, with no choice to make.

Osprey never trades one pillar for another: no safety bought with speed, no speed bought with boilerplate. Each domain gets a tool that competes with the best on its own terms. These are the domains proven so far, each by a product that runs today; add a row when a new one ships:

| You build | With Osprey | Show |
| --- | --- | --- |
| Desktop and mobile apps | Osprey Native: one app, drawn with SwiftUI, WinUI and Android widgets or on a GPU canvas | Issue Inbox, Storage, Tally |
| Backends | HTTP and WebSocket servers, SQL and storage behind handlers, fibers | Talon Bank |
| AI and ML | Python-flavor ports of `torch`, `transformers` and `numpy`; GPU kernels on Metal or OpenCL | GPT-2 from published weights |
| Audio | `@osprey/synth`: modular, FM, modal, physical and granular voices, buses, side-chain compression | [Perception](https://perceptionsynth.studio/), Prism DAW, Light Orchestra |
| Maths and proof | Formulas written in Lean, compiled to Osprey; its own proof kernel, which checks theorems that you write or import | Proof Workbench, Mathlib port |
| Web | WebAssembly, the browser playground, shared web clients | Playground, WebAssembly studio |
| Tooling | Compiler, language server, debugger, profiler, formatter, package manager, KLEE bug hunting | VS Code extension |

Name Windows whenever you list desktop platforms, and say which hosts run which app.

The domains hold together because their boundaries are **effects**: typed, checked by the compiler, and swappable without touching the code that uses them. Effects are the reason, not the headline.

## Safe, elegant, fast

Say all three together, in this order, on first mention. Dropping them from the homepage, README or an introduction is a regression. Tie every feature to one of them; a feature that fits none stays out of introductory copy.

- **Safe: no part can crash another.** No panics. Failures are `Result` values the caller must handle, matching is exhaustive, integer arithmetic follows an explicit `Arith` policy, and effects make outside work visible.
- **Elegant: more program, less text.** Inferred types, effects instead of plumbing, concurrency without a separate async form. Less text is cheaper for AI agents and easier for people.
- **Fast: native from the start.** LLVM native code with no VM or JIT warm-up, static handler selection, lightweight fibers, GPU kernels when a handler asks for them. Quote the [benchmarks](https://ospreylang.dev/benchmarks/) as early signals, never as a verdict: on one machine, Osprey with ARC takes about 1.3× Rust's time and 1.6× C's on the geometric mean, is within 10% of C or faster on 10 of 26 small programs, and is several times faster than TypeScript on Node.js. Say the programs are small, and quote ratios only from that page, with its CPU and Osprey commit. Every relative figure links the published benchmark.

## Osprey Native and real apps

**[Osprey Native](https://ospreynative.dev) is a headline feature:** a full app toolkit that competes with React Native, Flutter and Compose Multiplatform. One Osprey app compiles ahead of time to native code and draws with each platform's own widgets or on a GPU canvas. Products are already built on it, and apps such as [Perception](https://perceptionsynth.studio/) are nearing production readiness. Show the running app, not a maturity label, and link to the Native site and its [messaging brief](https://github.com/Nimblesite/osprey-native/blob/main/docs/messaging/osprey-native.md) for the full pitch.

## Write it once, run it anywhere

Show the same code running in two places, with nothing rewritten:

- **Apps:** Issue Inbox's screens and logic run on iPhone and Android unchanged.
- **AI:** GPT-2 is written once and runs on the CPU or the GPU.
- **Backends:** an installer writes to the real disk; its test swaps in a full disk and checks the rollback.
- **Audio:** a gain formula is written in Lean; the Prism DAW and its offline renderer call the same compiled code.

Short on space? Keep the one example that fits the audience.

## By audience

- **App developers:** "Write your app once and ship it with each platform's own widgets. No JavaScript engine, no toolkit drawing copies of the widgets."
- **Python and ML:** "Keep `def`, `lambda` and f-strings; gain static types and native GPU kernels. GPT-2 runs from the published weights."
- **Backend:** "No panics, no hidden I/O. Every failure is a `Result`; every outside call is an effect you swap in tests."
- **Audio:** "Patch, mix and render in one language, with the DSP maths written as formulas. No collector pauses under ARC."
- **Mathematicians:** "Write the formula in Lean and run it as compiled Osprey."
- **Skeptics:** "Here is a real app and its test suite; try it on your workload." Then link the [limits](#qualifications-to-preserve).

## Order and form

1. **What it's for**, with one real example.
2. **Effects:** `effect` declares a need, `perform` requests it, a `handler` or `handle` block provides it. Show storage, logging, platform services or tests.
3. **Types:** inference removes annotations; exhaustive matching and `Result` keep cases and failures visible.
4. **Syntax flavors:** one language, written in whichever syntax flavor you know. Today: Default (`.osp`, braces), ML (`.ospml`, indentation), Python and TypeScript; Dart is next. The set is open: more are on the way, and soon you will be able to bring your own syntax or invent one. ❌ Never state a fixed number of flavors ("four flavors", "three syntaxes"). Say **syntax flavor** and define it on first mention; Default is selected first.
5. **Platforms:** Osprey Native, WebAssembly, C ABI libraries for mobile hosts.

A short intro needs point 1, proof and one next step: the playground, an example or a guide. Homepage section labels are words, never numbers. A video shows one change and narrates what is on screen.

## Wording

- Plain English everywhere, with no jargon.
- Show, don't tell: videos of real footage, screenshots of the real apps and runnable examples, with concrete verbs. Not slogans, repeated summaries or compiler delivery logs. Keep each limit beside the claim it qualifies.
- Say "Python flavor" for Osprey, and start its samples with `# osprey: flavor=python`. "Python" means CPython. Never imply an arbitrary Python or TypeScript program or package runs unchanged, that a marker comment ports a program, or that the compiler offloads it automatically.
- A callable handler runs the zero-argument function passed to it; creating the handler runs nothing. `handle` covers the rest of its block; the old `in`/`do` forms are invalid.
- Value operations return to their callers. Declared `control` operations may resume or answer directly; resumption restores the handled scope.
- Static handler selection removes runtime effect dispatch, not every call or allocation. Never say "zero-cost".
- Compare other languages through specific semantics and executed examples. No claims of completeness, unmeasured speed, or replacing Swift, Python or Rust: Osprey hosts and interoperates with platform code.
- A specification is not proof of implementation. The [effects spec](../specs/language/0017-AlgebraicEffects.md) defines semantics, [the effects plan](../plans/safety/algebraic-effects-and-structured-concurrency.md) records limits, and the [handler examples](https://github.com/Nimblesite/osprey-examples/blob/main/src/osprey/examples/handlers/README.md), [bank](https://github.com/Nimblesite/osprey-native/blob/main/src/osprey/examples/talon/README.md) and [mobile apps](https://github.com/Nimblesite/osprey-native/blob/main/src/osprey/examples/mobile/README.md) demonstrate them.

## Qualifications to preserve

- **Effects:** multishot is deferred ([MULTI-DEFERRED](../specs/language/0017-AlgebraicEffects.md#multiplicity--multi-axis)): never advertise it. A `once` continuation is deep, single-shot and native only; WebAssembly and mobile C ABI targets reject that one capability before linking, and support value effects and static discharge. Owned escaping resumptions and full scoped row polymorphism are the effects plan work.
- **Arithmetic:** in shipped builds (0.39.2), integer arithmetic follows runtime `Arith` policies and device-kernel faults abort instead of recovering, so qualify no-trap claims until [the target error model](../plans/safety/error-model.md) lands (`Arith` sealed behind `try`, GPU kernel faults returned as `Result`, and `checkedAdd`/`checkedSub`/`checkedMul` returning `Result<int, ArithFault>`). Formulas generated from Lean keep IEEE float division. See [arithmetic effects](../specs/language/0037-ArithmeticEffects.md).
- **Memory:** native builds default to tracing GC; ARC is the alternative, and Windows native users must select ARC. Explain the GC tradeoff concretely: no reference-count updates, but delayed reclamation and collection pauses. Neither needs ownership annotations, and neither is universally faster. Compile-time ownership rejects transfers the compiler cannot prove. A self tail call runs as a loop; other tail calls are not guaranteed to reuse the stack.
- **Mobile ABI:** mobile C ABI targets default to ARC. [Host ABI version 1](../specs/compiler/iOSCodegen.md#calling-the-host-ios-host-imports) copies host-import strings into Osprey memory; hosts copy exported text, then call `osprey_release_string` exactly once and never libc `free`. Platform networking belongs to the native host.
- **Packages:** the folder registry, publication, resolution, verified fetching and locked builds run today (plan 0020). The hosted package site, authenticated public publishing and trust services are planned. See the [package guide](../../src/toolchain/website/src/docs/package-manager.md).
- **GPU:** vendor-neutral Metal and OpenCL with software binary64; CUDA interop is separate. Buffers stay on the device; tokenization, loading and readback stay on the host; kernels are not fused. Device transcendentals can differ from host libm in the last digit. Never claim automatic offloading, universal acceleration or bit-for-bit transcendental parity. Shared tensor storage over the Python bridge is planned. See the [GPU contract](../specs/runtime/0034-GPUComputation.md).
- **Audio:** Prism renders offline and then plays; there is no real-time audio callback yet. VST3 hosting is incomplete. The full DAW runs on macOS; Windows runs the patch editor.
- **C interop:** calling C crosses Osprey's memory-safety boundary. Package publication rejects native `extern` declarations, which does not confine untrusted packages at runtime; see [supply-chain controls](../../src/toolchain/website/src/docs/package-manager.md).

Update a claim when its implementation and verification change.

## Proofs

**Only a few lines of the compiler and a few functions of the C runtime count as proven, all generated from Lean. No emitted IR does.** Call all other code tested, and any other theorem explanatory. Never quote a score in prose. What a proof has to do before you may say otherwise: [AGENTS.md](../../AGENTS.md#-proofs).

A proof has to be about real code, never a model of it ([CORRECT-BY-CONSTRUCTION](../specs/tooling/MathToCode.md#correct-by-construction-correct-by-construction)). Correct by construction: the code that ships is generated from the proven definition. IR to Lean: the theorem is about the IR that the compiler really emits, and it proves that IR and nothing else. Only these two may be called verified, and only they count in the formal verification score ([scores](../specs/tooling/ProofGuard.md#scores-proof-guard-scores)). Always say which code a figure covers, and never say that Osprey proves its compiler. A model only explains a design and is evidence for nothing. Formulas written in Lean compile to Osprey. Lean is a trusted reference that Osprey checks itself against, never a rival.
