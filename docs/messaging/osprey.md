# Writing about Osprey

This brief governs every word about Osprey: the homepage, README, videos, docs, talks and posts. Pair it with the [design system](../../src/toolchain/website/design_system.md).

## The answer

> **Osprey is a safe, elegant and fast programming language for apps, servers and GPU code. Typed effects keep side effects out of your logic: code asks for what it needs, a handler decides what happens, and the compiler checks every request is handled. It already runs a full DAW, phone apps, web servers and GPT-2.**

What it is, why you would want it, then the proof. Longer pitches expand these sentences and never replace them. Be proud of the apps: they run today, so never write "can", "aims to" or "early". Name several kinds of app, never one alone: a single name reads as the only one. Let the list impress, without adjectives such as "serious". Avoid "general purpose" and "one language for everything".

## The apps are the proof

Show the running app first, then say what it shows.

| App | What it is | What it shows |
| --- | --- | --- |
| [Perception](https://perceptionsynth.studio/) | A full DAW: timeline, piano roll, mixer, modular patches and the synthesis itself. Installers for Mac, Windows and Linux | Osprey does demanding UI and audio in one language |
| [Osprey Agent, Storage, Casting](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples) | Desktop apps drawn with SwiftUI, WinUI or a GPU canvas | Real platform controls, or your own pixels |
| [Talon Bank](https://github.com/Nimblesite/osprey-native/blob/main/src/osprey/examples/talon/README.md), [Issue Inbox](https://github.com/Nimblesite/osprey-native/blob/main/src/osprey/examples/mobile/README.md) | Talon Bank on web, iPhone and Android, with an Osprey server; Issue Inbox on iPhone and Android | One codebase, front to back |
| [Osprey Packages](https://packages.ospreylang.dev/) | The live registry, its server and its client | Osprey runs its own infrastructure |
| [GPT-2](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/examples/llms/gpt2) | Published weights, generating text and training | One model on the CPU, Metal or OpenCL |
| [Wonderous on Flosprey](https://flosprey.dev/) | An unfinished port of a whole Flutter app. One mention is enough | Dart-flavor code runs with no Dart VM |

Name Windows whenever you list desktop platforms.

## Where Osprey is ahead

Other new languages have some of these. Lead with the combination, and with the apps that use it.

1. **Effects in apps people install.** Effects with handlers mostly live in research languages. In Osprey they run a DAW, phone apps, servers and GPU code.
2. **The UI toolkit comes with it.** [Osprey Native](#osprey-native) covers Mac, Windows, iPhone, Android and the web. Others have UI libraries too: lead with the phones.
3. **Your syntax.** Default, ML, Python, TypeScript and Dart (preview) are syntax flavors of one language, mixed in one project.
4. **Your memory model.** Tracing GC, Perceus ARC or compile-time ownership, with the same source.
5. **CPU or GPU by swapping a handler.** The model's code does not change.
6. **The tools are there.** Compiler, VS Code extension, debugger, profiler, tests with coverage, package registry and bug hunting with KLEE.

### Against the new languages

Checked 2 January 2027. Recheck before quoting: these move monthly.

| Language | Where it stands | Osprey's edge | Its edge |
| --- | --- | --- | --- |
| [Koka](https://github.com/koka-lang/koka) 3.2 | Its README says it is a research language, "not quite ready for production use" | Installable apps, a UI toolkit, a package registry | Years of effects research; Osprey's ARC follows its Perceus |
| [Effekt](https://github.com/effekt-lang/effekt) 0.91, [Flix](https://flix.dev/) 0.82 | Effect languages from universities. Flix runs on the JVM | Native binaries and native UI | Flix: full effect polymorphism |
| [Blood](https://github.com/anomalyco/blood) 0.0.30 | Began December 2026, 35,000 stars. Calls itself "early pre-alpha". Its UI library runs on macOS, Linux and the browser | Handlers that stop or resume the work, iPhone and Android apps, a choice of memory models | Published speed results, model checking, far more attention |
| [Roc](https://github.com/roc-lang/roc) 0.1 | First numbered release, November 2026 | Effect handlers, and apps you can install | A far larger community |
| [MoonBit](https://www.moonbitlang.com/) 1.0 RC | Strong WebAssembly and tooling. Its community UI toolkit, [MoUI](https://gitcode.com/wzzc/MoUI/blob/main/README.md), calls mobile experimental | Effect handlers, and apps on both phone platforms | A 1.0 stability promise; far more packages |
| [Gleam](https://gleam.run/) 1.20 | Stable, with [companies in production](https://gleam.run/case-studies/) | Effects, native binaries, native UI, GPU | Stability, adoption and the BEAM |

**What to claim:** Osprey is further along than the other algebraic-effect languages at shipping real apps. **What not to claim:** "more mature than every new language". Gleam and MoonBit are ahead on stability, users and packages, and readers know it. Never write that a rival lacks a feature without checking its docs that day.

Our own feature timeline finds evidence for 17 of its 20 feature families in Osprey, the most of 37 languages (next: 16). Use it to choose topics, never as a public score: it matches keywords and misses features.

### What people look for

Google Trends, worldwide, 2026 (average interest; compare only within a line):

- Functional programming 50, new programming language 32, **algebraic effects 14**, memory safe language 6, fastest programming language 2. Say "typed algebraic effects" in headings; never lead with "fastest". Searches peaked in May and were near zero from October, so the apps still lead.
- Dependency injection 11, algebraic effects 2. Introduce effects as dependency injection that the compiler checks.
- New programming language 50, cross platform app 49, GPU programming 40, rust alternative 38, best programming language for AI 10, memory safe language 9. Google completes "memory safe languages without garbage collection", "compile typescript to native code", "best language for ai generated code" and "algebraic effects vs dependency injection". The homepage's "Why Osprey?" answers these as statements under Safe, Elegant and Fast, then memory and LLMs. Say each reason once on the page. ❌ A homepage FAQ.
- Formal verification 12, cross platform app 6, native app development 4. Proof work earns its own pages, within the [limits below](#proofs).

Developers also want [types that catch AI mistakes](https://github.blog/ai-and-ml/llms/why-ai-is-pushing-developers-toward-typed-languages/): say that the compiler catches the failures and side effects an agent forgets.

## Safe, elegant, fast

Say all three together, in this order, on first mention. Tie every feature to one of them, or leave it out of the introduction.

- **Safe.** No panics. Failures are `Result` values, matches cover every case, and an unhandled effect does not compile.
- **Elegant.** Types are inferred and effects replace plumbing. Less text is easier for people and cheaper for AI agents.
- **Fast.** LLVM native code, no VM, no JIT warm-up. In the December 2026 Intel Xeon [benchmarks](https://www.ospreylang.dev/benchmarks/), Osprey with ARC took 1.31× Rust's time and 1.64× C's on the geometric mean of 25 small programs. Link the results and name the machine, memory model and workload.

## Effects

**One feature, three lengths of name:**

| Where | Write |
| --- | --- |
| Headings and titles, or when being explicit | **Typed algebraic effects**. Add **with continuations** where the page shows `resume` |
| Most places, on first mention | **Typed effects** |
| After that | **Effects** |

❌ "Effect system", and ❌ plain "algebraic effects" as Osprey's name for them. Keep "algebraic effects" for the theory, paper titles and other languages that use it.

- Few people search for any of these names, so always explain it in the next sentence. Over five years "algebraic effects" averages 5, "effect handlers" 2 and "typed effects" 1 on Google Trends: the full name in a heading covers both.
- [Blood](https://github.com/anomalyco/blood) also says "typed effects", for services that a function lists and the compiler fills in. Show the difference: an Osprey handler can also stop the work or resume it where it paused.

Then give the main message: **code asks, handlers decide.** The logic says what it needs and never how it is done. The handler around it chooses what happens: do the work, fake it, fail, retry, stop, or resume where the code paused. The compiler checks that every request is handled.

❌ "Swap what it runs on", "write the logic once" or a list such as "SwiftUI or WinUI, CPU or GPU" as the explanation. Choosing a backend is one use of a handler, not the point of effects. Mention it only as an example, after the main message.

Then show code:

1. `effect` declares what the code needs, `perform` asks for it, and a `handler` or `handle` block supplies it.
2. The app uses the real thing and the test swaps in a failure. The logic does not change.
3. Remove the handler, and the compiler names the missing operation.

Use what every developer knows: a database, an API, a login, a mock in a unit test. ❌ Songs, pets or other toys as the example. Keep examples under 20 lines. ❌ Abstract headings such as "the edge picks the disk".

## Osprey Native

**[Osprey Native](https://ospreynative.dev) is a headline feature** that competes with React Native, Flutter and Compose Multiplatform. One app compiles ahead of time and draws with each platform's own widgets or on a GPU canvas, with no JavaScript engine. Perception shows how far it goes. Its [own brief](https://github.com/Nimblesite/osprey-native/blob/main/docs/messaging/osprey-native.md) has the full pitch.

## By audience

- **App developers:** "Write your app once, with each platform's own widgets or your own canvas. A full DAW already runs on it."
- **Python and ML:** "Keep `def`, `lambda` and f-strings; gain static types and GPU kernels. GPT-2 runs from the published weights."
- **Backend:** "Every failure is a `Result`, and every outside call is an effect you swap in tests."
- **Audio:** "A whole DAW, from its window to its oscillators, in one language."
- **Mathematicians:** "Write the formula in Lean and run it as compiled Osprey."
- **Skeptics:** "Install Perception, then read its source." Then link the [limits](#qualifications-to-preserve).

## Wording

- Plain English and real footage. One idea per section.
- Say **syntax flavor** and define it on first mention. Default comes first. ❌ A fixed number of flavors: more are coming.
- "Python flavor" is Osprey; "Python" is CPython. Never imply that an arbitrary Python, TypeScript or Dart program runs unchanged.
- Never say "zero-cost". Static handlers remove run-time effect dispatch, not every call or allocation.
- Compare other languages through executed examples and dated facts, with the link.
- A specification is not proof that a feature works. Check the code or [feature status](https://www.ospreylang.dev/status/).

## Qualifications to preserve

- **Effects:** multishot is deferred ([MULTI-DEFERRED](../specs/language/0017-AlgebraicEffects.md#multiplicity--multi-axis)): never advertise it. Resumable `control` effects are single-shot and native only; other handlers work on every target.
- **Arithmetic:** an unhandled overflow or zero divisor does not compile; `try` turns it into a `Result`, in GPU kernels too. ❌ The old "`Arith` policy" wording. A GPU that fails to start or run reaches the `GpuBackend` handler instead.
- **Memory:** always name all three models. GC is the default on macOS and Linux; ARC is the default on phones and WebAssembly, and Windows needs it. All three models are designed to be memory safe: say "tested". Calling C leaves that safety behind.
- **GPU:** lead with breadth: one elegant syntax for every GPU, and vendor-specific code only where a program needs an API that only one vendor has. Metal drives Apple GPUs, OpenCL is the route to AMD, Intel and NVIDIA, and CUDA is on the way, marked `🚧 not released yet`. Our recorded GPU runs are all on an Apple M4 Max, so ❌ "tested on" AMD, Intel or NVIDIA until one is recorded. ❌ "Without CUDA" as a selling point. Say it is about running and training LLMs before any number: "training" alone tells nobody what is being trained. Never claim automatic offloading or identical last digits. GPT-2 trains about three times faster on an M4 Max GPU than on its CPU, and generates no faster.
- **Packages:** the registry checks digests and refuses native binaries. That does not sandbox a package at run time.
- **Perception:** hosted VST3 plug-ins do not work on Windows yet. Perception as a VST3 is separate. Check its [brief](https://github.com/Nimblesite/perception/blob/main/docs/messaging/perception%20messaging.md) first.

Update a claim when its implementation and verification change.

## Proofs

**Only a few lines of the compiler and a few functions of the C runtime count as proven, all generated from Lean. No emitted IR does.** Call all other code tested, and any other theorem explanatory. Never quote a score in prose. What a proof has to do before you may say otherwise: [AGENTS.md](../../AGENTS.md#-proofs).

A proof has to be about real code, never a model of it ([CORRECT-BY-CONSTRUCTION](../specs/tooling/MathToCode.md#correct-by-construction-correct-by-construction)). Correct by construction: the code that ships is generated from the proven definition. IR to Lean: the theorem is about the IR that the compiler really emits, and it proves that IR and nothing else. Only these two may be called verified, and only they count in the formal verification score ([scores](../specs/tooling/ProofGuard.md#scores-proof-guard-scores)). Always say which code a figure covers, and never say that Osprey proves its compiler. A model only explains a design and is evidence for nothing. Formulas written in Lean compile to Osprey. Lean is a trusted reference that Osprey checks itself against, never a rival.
