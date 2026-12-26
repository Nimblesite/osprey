---
layout: page.njk
title: "Why Osprey Split Into Four Repositories (and What Shipped in v0.38.0)"
excerpt: "Past 600,000 lines of code, Osprey Native, Osprey Packages and Perception had outgrown the compiler repository. Each now ships from its own public repository with its own CI and website, while v0.38.0 lands binary I/O, emitted-IR proofs and sharper editor tooling."
description: "Why Osprey moved Osprey Native, Osprey Packages and Perception into their own repositories without submodules, plus what shipped in Osprey v0.38.0."
date: 2026-12-06
tags: ["blog", "architecture", "osprey-native", "packages", "perception", "releases"]
author: "Christian Findlay"
readingTime: 6
image: /assets/images/blog/splitting-osprey-repos.png
imageWebp: /assets/images/blog/splitting-osprey-repos.webp
imageAlt: "A sculpted osprey in flight separates into four pieces representing the compiler, Osprey Native, Osprey Packages, and Perception."
---

Monorepos are comfortable until every compiler change has to wait on a digital audio workstation, a hosted package registry, and five platform UI hosts. [Osprey](/) is safe, elegant and fast — and the products built in it had grown large enough that keeping everything inside one repository was slowing all of them down.

By late November, `Nimblesite/osprey` had passed **600,000 lines of code**. Every pull request to the compiler was carrying the full test suites of a hosted package manager, an audio synthesizer and DAW, and native application hosts for macOS, Windows, Linux, iOS, Android and the web. At the same time, those products deserved their own release schedules, issue trackers, documentation and websites instead of living as subdirectories of a language toolchain.

Across releases `v0.35.0` through `v0.38.0`, we split the three products out into their own public repositories — preserving full git history via `git filter-repo` — and turned `Nimblesite/osprey` back into a focused compiler, runtime, proof kernel and tooling repository.

## What moved out

| Product | Repository | Website | What moved |
| --- | --- | --- | --- |
| **Osprey Native** | [Nimblesite/osprey-native](https://github.com/Nimblesite/osprey-native) | [ospreynative.dev](https://ospreynative.dev/) | `@osprey/native`, `@osprey/ferroui`, `@osprey/graphics`, `@osprey/signal_flow`, `@osprey/uitest`, SwiftUI, WinUI, Android and Web hosts, the Proof Workbench, and native apps (Issue Inbox, Talon Bank, Storage, Casting, Osprey Agent) |
| **Osprey Packages** | [Nimblesite/osprey-packages](https://github.com/Nimblesite/osprey-packages) | [packages.ospreylang.dev](https://packages.ospreylang.dev/) | The package manager (`osprey-pkg`), registry web app and API (`osprey-registry`), lockfile byte verification and registry contract suites (~42k lines, 377 files) |
| **Perception** | [Nimblesite/perception](https://github.com/Nimblesite/perception) | [perceptionsynth.studio](https://perceptionsynth.studio/) | The transparent music studio, `@osprey/synth` and its DSP proofs, the VST3 host and Light Orchestra (~171k lines, 188 files) |

The compiler repository keeps the language frontend and syntax flavors, the LLVM and direct WebAssembly (`wasm32-direct`) backends, the C and WASI runtimes, the proof kernel, `osprey lsp`, `osprey hunt`, the VS Code extension, standard packages published through GitHub Actions, and the generated C ABI boundary (`native.td` to `native_abi.h`).

{% figure "/assets/images/blog/osprey-native-talon-macos.png", "Talon Bank macOS native application built with Osprey Native running in its own Nimblesite/osprey-native repository", "Osprey Native apps like Talon Bank now ship on their own cadence from Nimblesite/osprey-native." %}

One immediate payoff: neither `osprey` releases nor the VS Code extension bundle downstream products anymore. Each product deploys on its own rhythm — Osprey Packages ships to its hosted registry infrastructure, Perception ships its studio builds (macOS for the full studio; Windows for the patch editor), and Osprey Native ships host kits and native apps — without waiting for a compiler tag.

{% figure "/assets/images/blog/perception-timeline-studio.png", "Perception digital audio workstation showing multi-track arrangement timeline and synthesizer instruments from Nimblesite/perception", "Perception (~171k lines) now builds and ships independently from Nimblesite/perception." %}

## No submodules, no dependency cycles

Splitting a monorepo often trades one headache for another: git submodules that go stale on every branch, or circular dependencies between a compiler and its consumers. We avoided both with an asymmetric boundary.

```mermaid
flowchart LR
  Compiler["Nimblesite/osprey<br/>Compiler, runtimes, proof kernel, LSP"]
  Release["Versioned Release Tag + Registry<br/>(osprey binary, WASI/proof kit, @osprey/*)"]
  Native["Nimblesite/osprey-native<br/>ospreynative.dev"]
  Packages["Nimblesite/osprey-packages<br/>packages.ospreylang.dev"]
  Perception["Nimblesite/perception<br/>perceptionsynth.studio"]
  Canaries["ospreylang CI Canaries<br/>(Linux, macOS, Windows)"]

  Compiler --> Release
  Release -->|"pins osprey-version"| Native
  Release -->|"pins osprey-version"| Packages
  Release -->|"pins osprey-version"| Perception
  Native -->|"main (make canaries)"| Canaries
  Packages -->|"main (make canaries)"| Canaries
  Perception -->|"main (make canaries)"| Canaries
```

1. **Downstream repositories pin released tags.** Each product repository records the released Osprey tag it builds against in `osprey-version` and consumes standard packages from the registry. Its own CI runs its full three-phase test and coverage gates (85%–98% coverage) independently.
2. **Compiler releases read nothing from downstream repos.** Building `osprey`, packaging the tarballs and VSIX, and deploying this website touch zero files from `osprey-native`, `osprey-packages` or `perception`.
3. **Compiler CI runs targeted canaries against each product's `main`.** Instead of duplicating hundreds of downstream tests on every compiler pull request, `ospreylang` CI clones each public repository's `main` at test time (`make downstream`) and runs each repo's own `make canary` smoke journeys across Linux, macOS and Windows. If a compiler change breaks a real app, the canary catches it before merge without pinning files or managing submodule commits.

## What else shipped through v0.38.0

The repo split happened alongside a heavy stabilization and verification push culminating in [`v0.38.0`](/docs/releases/). Here are the headline changes now live in the released binaries and VS Code extension:

### Emitted-IR formal verification ratchet

Proving properties about a hand-written model of your compiler is useful; proving properties about the **exact LLVM IR the compiler emits** catches real codegen bugs. We extracted [`@osprey/ir-lean`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/ir_lean) as a standalone package, compared its translation with a CPython xDSL oracle, and enforced a strict CI ratchet on emitted-IR proof coverage.

Every pull request must keep or raise the share of emitted IR translated and proved — now covering bounds checks, fiber lifetime ([EmittedFiberLifetime.lean](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/benchmarks/proof/tools/EmittedFiberLifetime.lean)), ownership and ARC runtime paths, and checked-overflow `safeSquare` — replayed by Osprey's own proof kernel across tracing GC, ARC and WebAssembly. Every release tarball now ships `proof-tools/ir_lean` and the Lean model alongside `wasi-shim.mjs` and the `wasm32` runtime archives, and the [Proofs documentation](/docs/proofs/) has been reorganized into three focused guides, including a new [Dependent types guide](/docs/proofs/dependent-types/).

{% figure "/assets/images/blog/repo-split-proof-coverage.png", "proof-coverage-floor.json ratchet floor and the four standalone Osprey repositories architecture summary", "The compiler repository enforces a strict ratchet on emitted-IR proof coverage while downstream products pin released tags." %}

### Binary I/O and raw HTTP bodies

Until `v0.38.0`, HTTP responses were text-only and writing raw bytes to disk was not available in the standard library, which blocked downloading images, archives and binary package assets in pure Osprey. `v0.38.0` adds [`writeFileBytes`](/docs/functions/writefilebytes/) and `httpResponseBodyBytes` across tracing GC, ARC and compile-time ownership, preserving NUL (`0x00`) and high (`0xFF`) bytes intact while rejecting out-of-range byte values (`outside 0..255`) as explicit `Result` errors.

{% figure "/assets/images/blog/binary-io-writefilebytes-playground.png", "Osprey Playground running writeFileBytes preserving NUL and 0xFF bytes while rejecting out-of-range byte 256 as a Result Error", "writeFileBytes writes raw binary headers including NUL (0x00) and 0xFF while rejecting out-of-range values as explicit Failures." %}

### Effects, memory safety and runtime hardening

- **Zero-leak ARC and ownership fixes:** re-performing a `control` operation inside a `control` handler arm no longer leaks payloads under ARC, `mapMerge` folds cleanly through one builder with zero shared blocks left live at exit under `--memory=ownership`, and `mapList` with `Result`-returning callbacks now compiles cleanly across all backends.
- **Transport and symbolic safety:** Linux TLS client writes run under a per-thread `SIGPIPE` guard, `osprey hunt` links modelled `exp2` and `exp2f` in its shipped KLEE bitcode runtimes so `pow(2.0, x)` no longer stops symbolic exploration, and armless `match` expressions are rejected during `--check` before reaching `clang`.

### Editor, diagnostics and open syntax flavors

- **One error, one file:** a parse error in one source file is now reported once on the file that owns it instead of cascading across every sibling file in the project.
- **No silent decoy icons:** Osprey UI renders unknown symbols with an explicit `osp-symbol-unknown` error marker instead of silently substituting an info icon, draft field sends no longer pause controls and drop concurrent button presses, and the VS Code Modules view drops the redundant grouping layer in favour of themed symbol colours.
- **Open-ended syntax flavors:** Default (`.osp`), ML (`.ospml`), Python and TypeScript are available today, Dart is next, and the compiler's flavor architecture is open — more flavors are on the way, and bringing or inventing your own syntax is on the roadmap.

## Try it

Osprey is actively evolving. Try it on your own projects and see how it fits your work.

- Install `v0.38.0` via the [installation guide](/docs/installation/) (`brew install nimblesite/tap/osprey`, `scoop install osprey`, or the VS Code extension).
- Read the full changelog on the [Releases page](/docs/releases/).
- Explore the three standalone product homes: [Osprey Native](https://ospreynative.dev/), [Osprey Packages](https://packages.ospreylang.dev/) and [Perception](https://perceptionsynth.studio/).
