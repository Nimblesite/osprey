---
layout: page.njk
title: Feature Status
description: "Check Osprey’s native, WebAssembly, mobile and Python targets, supported memory models, typed effects, GPU backends and current limitations."
date: "git Last Modified"
tags: ["status", "features", "roadmap"]
author: "Christian Findlay"
---

<span id="releases"></span>

{% if releases.latest %}**[Latest release {{ releases.latest.tag }}](/docs/releases/)** · {% else %}[Releases](/docs/releases/) · {% endif %}[Install Osprey](/docs/installation/) · [Target support](#target-support) · [Current limits](#current-limits)

Osprey compiles [apps, servers and GPU programs](/docs/apps/) to native code or WebAssembly. It also builds libraries for Swift, Kotlin, Python and other hosts. The target determines which effects, memory models and devices you can use.

<span id="algebraic-effects"></span>

## Typed algebraic effects

Code asks for a file, a database or a network operation. [A handler decides what happens](/docs/effects/). The compiler rejects unhandled requests, including those made through helpers and callbacks.

- Callable `handler` values, captured handler factories, composition and rest-of-block `handle`.
- Typed operations that return values and explicit `control` operations that can stop the computation.
- `return` clauses that transform normal completion.
- `handle static` and static handler values that remove handled effect dispatch after source validation.
- Compile-time rejection of unhandled integer overflow and zero divisors. [`try`](/spec/0037-arithmeticeffects/) turns a fault into a `Result`, and a fault in a GPU kernel comes back as a `Result` too.

Regular handlers and compile-time (`handle static`) handlers run on native, WebAssembly and mobile targets. Resumable `control` effects (single-shot continuations) require the native target; multi-shot continuations are deferred ([effects specification](/spec/0017-algebraiceffects/#multiplicity--multi-axis)). Open `!e` annotations work in closed programs; full effect-row polymorphism and structured concurrency are in progress. [The effects plan](https://github.com/Nimblesite/osprey/blob/main/docs/plans/safety/algebraic-effects-and-structured-concurrency.md) tracks the remaining effects and concurrency work.

The [banking](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/talon) and [mobile](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/mobile) examples use these handlers at their application boundaries.

## Implemented foundations

- Open [syntax flavors](/docs/flavors/): Default (`.osp`), ML (`.ospml`), Python (`.py`) and TypeScript (`.ts`) today, all parsed into the same syntax tree. Dart and [Clojure](/docs/clojure/) are in preview
- Hindley–Milner type inference, algebraic data types and exhaustive pattern
  matching for supported patterns
- User-defined generics, declaration-site variance, generic effects and explicit
  call-site type arguments in Default and ML.
- Immutable persistent lists and maps
- [Dense computation buffers](/spec/0034-gpucomputation/) with typed kernels and explicit arithmetic policies. Kernels and matrix products run on Metal or OpenCL when `OSPREY_GPU` selects a device, and on the CPU otherwise; buffers stay on the device between kernels. Known let-bound kernels retain their original captures when extracted.
- Isolated native fibers and channels; the current runtime uses one OS thread per fiber
- Native HTTP, WebSocket, binary file and HTTP body (`writeFileBytes`, `httpResponseBodyBytes`), process and C FFI runtime APIs
- Three [memory models](/docs/memory/) designed and tested for memory safety. Choose tracing GC, Perceus ARC (`--memory=arc`) or compile-time ownership (`--memory=ownership`).
- A [proof kernel](/docs/proofs/) that checks theorems you write or import. Osprey's own compiler, runtime and emitted code are tested, [not proven](/docs/proofs/formal-verification/#where-osprey-stands-today)
- [Guarantees](/docs/guarantees/): `@bound` integer ranges on function parameters and `@requires`/`@ensures` ranges on effect operations, checked at every call, `perform` and handler by the `bounded` type discipline in every syntax flavor, with guarded effects handled only by checked modules; and `@osprey/prop` property tests that shrink each failure to its smallest input
- Native and `wasm32-wasip1` compilation, iOS, macOS and Android C ABI targets, and [Python-hosted native libraries](/spec/0042-pythoninterop/) with scalar calls, exception results and opaque object handles
- Compiler-backed formatting, documentation generation, testing, profiling and
  language-server commands
- Mixed-flavor projects with live cross-file editor analysis, project layout warnings, visible state boundaries and compiler-checked import repairs
- Module signatures and opaque types. Opaque records, unions and manifest aliases are abstract outside their module, and importers are checked against a signature's declared types
- [HTML API documentation](/docs/documentation/) for public modules in Default
  and ML, with executable examples, Markdown guides, custom CSS, three themes,
  offline search and responsive navigation

The runnable programs in
[`src/osprey/tests/regressions/`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/tests/regressions)
are compiled and compared with checked-in expected output.

## Target support

| Target | Output | Runtime boundary |
| --- | --- | --- |
| `native` | Executable for the host platform | Resumable effects. macOS and Linux default to GC and also support ARC and ownership. Windows requires ARC. |
| `python` | Shared library and C header on Linux/macOS | Loaded by CPython through `osprey-interop`; scalar ABI and opaque Python handles; rejects `control once` continuations (shipped builds reject dynamic `control`), fibers, HTTP/WebSocket and process spawning |
| `wasm32` | WebAssembly module | WASI/browser host; ARC by default; tracing GC is rejected; unsupported features rejected before code generation |
| `ios`, `ios-sim` | ARM64 static archive and C header | Swift host, iOS 15 minimum; ARC by default; tracing GC and resumable `control` effects are rejected (regular and `handle static` handlers run) |
| `macos` | ARM64 static archive and C header | Swift host, macOS 12 minimum; ARC by default; same C ABI restrictions as the iOS archive |
| `android-arm64`, `android-x64` | ARM64 or x86-64 static archive and C header | Android host and JNI, API 26 minimum; ARC by default; tracing GC and resumable `control` effects are rejected (regular and `handle static` handlers run) |
| `linux-x64`, `linux-arm64` | Static archive and C header for that Linux | Desktop hosts such as Osprey Native; native ARC runtime |
| `windows-x64` | DLL and C header | WinUI host (MinGW clang, ARC runtime) |
| `wasm32-direct` | WebAssembly module, the same as `wasm32` | Built without LLVM, clang, `wasm-ld` or a WASI sysroot |

The compiler rejects unsupported target operations during `--check`, `--llvm`, and compilation. The iOS, macOS and Android archive targets reject resumable `control` effects and unavailable built-in process, HTTP, and WebSocket operations. Their hosts provide platform networking through the C boundary. The `macos` archive target is separate from an ordinary native macOS executable; its [Swift host contract](/spec/0038-iostarget/#mac-host-ios-macos-host) applies. WebAssembly rejects resumable `control` effects, terminal control, and arbitrary C imports; cooperative fibers ([CONCURRENCY-WASM](/spec/0011-lightweightfibersandconcurrency/)), regular and `handle static` handlers, approved browser imports and supported host filesystem operations remain available.

[Issue Inbox](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/mobile) demonstrates the same Osprey project on iOS and Android, including ML modules and a small Default-flavor C entry point. Its screenshots come from actual simulator/emulator runs. Earlier builds were verified on a physical iPhone and through the shared C ABI on both Android ABIs. Those platform runs predate the callable handler migration; current checks cover shared domain behavior, LLVM/ABI generation, and native C entrypoints on Linux. Simulator, emulator, device, and hosted CI execution must be refreshed for the migrated sources; see the [validation record](https://github.com/Nimblesite/osprey-native/blob/main/src/osprey/examples/mobile/README.md#validation).

## Source compatibility

The current development build rejects these older forms:

- `handle … in …` and ML `handle … do …` are removed. Use `let h = handler E { … }` then `h(work)`, or a rest-of-block `handle`. Operations that use `resume` must be declared `control`.
- Integer `+`, `-` and `*` return `int`. Use [`try`](/docs/error-handling/) to turn overflow or division by zero into a `Result`. Unhandled faults stop compilation.
- Both sides of a comparison need the same type. For example, `true < 1` is a type error.
- Collect a `map`/`filter` pipeline with `toList` before returning it or passing it to a separately compiled function.
- `//!` must be the first item of the file, namespace or module it documents; elsewhere it is a compile error. Use `//` for ordinary comments.

## Current limits

- A function that calls itself in tail position runs as a loop. Other tail calls are not guaranteed to reuse the stack.
- A project is assembled from source, so a signature item with no implementation is an error. A module constant of an opaque type reaches a client as a bare literal; export a function instead.
- WebAssembly and hosted libraries default to ARC and reject tracing GC. WebAssembly and Apple hosts also support ownership when the corresponding runtime is available. Omit the memory flag to use the default.
- Hosted archives preserve application globals across calls and expose `osprey_release_string` for owned string results, without a public library-wide teardown API.
- `float` GPU kernels run in software binary64 and `float32` kernels in the device's native binary32, with no kernel fusion, so small kernels are launch-bound: GPT-2 trains about three times faster on an M4 Max GPU than on its CPU and generates no faster. `gpuScan` and `gpuFilter` have no device form; a selected device stops the run on them. Recorded hardware acceptance covers Apple GPUs. iOS, Android and WebAssembly support the CPU buffer backend; an explicit device selection fails because these targets carry no GPU adapter.
- C integrations are outside Osprey's memory-safety guarantee.
- Contracts check integer ranges on effect operations and bounded parameters only. General `@requires`/`@ensures` predicates, `@law` proofs and checking a contracted module that imports another are specified ([spec 0058](/spec/0058-contractsandverifiedcode/)) but not built.
- Symbolic bug hunting ships as [`osprey hunt`](/docs/hunt/) (symbolic execution by KLEE) with symbolic stdin and files and native replay; the typed function harness, `libkleeRuntest` replay, regression-test generation, Windows and the comparison benchmarks are not built. See the symbolic bug hunting section of [the memory safety plan](https://github.com/Nimblesite/osprey/blob/main/docs/plans/safety/memory-safety-and-compile-time-ownership.md#symbolic-bug-hunting).

## Performance

In the [December 2026 Intel Xeon benchmarks](/benchmarks/), Osprey with ARC took 1.31× Rust’s time and 1.64× C’s, using the geometric mean across 25 small programs. Select a machine and workload to compare run time and peak memory.
