# WebAssembly Target [WASM-TARGET]

`osprey --target=wasm32 --compile` emits a `wasm32-wasip1` command module with ARC memory management.
The backend reuses Osprey's LLVM IR, compiles it with clang, and links it with
`wasm-ld`, wasi-libc, and the portable Osprey runtime archive.

The portable language core runs under a WASI host. CI compiles and validates the
hello fixture, runs it through Node's WASI host and the browser shim, then runs
`OSPREY_TARGET=wasm32 zsh src/toolchain/crates/run_test_corpus.sh` — the same corpus harness
the native backend uses, pointed at the other code generator. It compiles every
program under `src/osprey/tests/` to wasm32, runs it under Node's WASI host, and compares
stdout byte-for-byte to the same `.expectedoutput` golden the native run must
match. Only an explicit compiler diagnostic that ``target `wasm32` does not support`` a named capability qualifies as `SKIP`; the excluded programs and their diagnostic reasons are pinned in `src/osprey/tests/WASM_UNPORTABLE.txt`. Unexpected linker errors fail, as do other build or runtime errors. CI requires
`TEST_CORPUS_FAIL=0`, `TEST_CORPUS_GOLDEN_FAIL=0` and
`TEST_CORPUS_GOLDEN_MISSING=0`, plus a golden floor so coverage cannot quietly
shrink — currently 213 on wasm32 and 285 natively (`src/toolchain/crates/run_test_corpus.sh`, with no
override). The floor ratchets up as goldens are added and is never
lowered to turn a red build green.

The wasm runtime includes strings, persistent collections, JSON, file operations, random/input, test and coverage hooks, the effect-handler stack, profiler stubs, and the browser host bridge. It includes fibers and channels, which run on the one WASI thread in spawn order ([CONCURRENCY-WASM](../language/0011-LightweightFibersAndConcurrency.md#fibers-on-wasm32-concurrency-wasm)). It excludes sockets, HTTP/WebSocket, process APIs, terminal APIs, and general FFI. Effect semantics and capability requirements are defined in [Algebraic Effects](../language/0017-AlgebraicEffects.md); shipped backend support is tracked in [the effects plan](../../plans/safety/algebraic-effects-and-structured-concurrency.md). The compiler rejects unavailable capabilities before emission or linking.

## Browser compiler [WASM-BROWSER-COMPILER]

The browser build compiles Osprey ML and Dart source to a WASI Preview 1 module.
A web worker hosts the compiler as a WASI command and runs the result with the
same browser shim used by the WebAssembly examples. The compiler uses the direct
emitter and the bundled ARC runtime. Neither compiling nor running sends source
to a server. The browser applies the capability sandbox and rejects sources that
require an external type checker. Projects supply an Osprey manifest and their
source files together as JSON `[manifest, [[relativePath, sourceText], …]]`. The
compiler resolves Dart libraries and Osprey ML modules in the same compilation. Interactive apps export the browser dispatcher
and may read virtual files supplied by their browser host.

The playground has the same examples in ML, Dart, Default and Python syntax, with the same results. Clojure has the SQLite database and the language tour too, and examples of its own, for its programs have no projects, effects or C calls ([FLAVOR-CLOJURE-BOUNDARY]). The address `/playground/#example/sqlite` opens the database example. It opens on Orrery ([FERROUI-WASM-NATIVE]) and compiles and runs it by itself, unless the reader does something first; the program of a shared link waits for Run. A compiler or FerroUI library whose download was cut short is fetched once more. Each app's main file is written in every syntax; the files it shares are ML. `tests/same-apps.spec.js` holds the four lists equal and runs every example.

`make -C src/toolchain/website wasm-browser-compiler` rebuilds the compiler and runtime and checks both
flavors using the same browser host as the worker.
`make -C src/toolchain/website wasm-flosprey-counter` exercises the Dart Counter app
with the Flosprey port of Flutter and checks that a tap changes the displayed count.

## Target Triple [WASM-TARGET-TRIPLE]

The WASI Preview 1 target is `wasm32-wasip1`. wasi-libc
provides the C allocation, string, formatting, memory, and stdout functions used
by the portable runtime. Browser execution uses the WASI Preview 1 shim in
`src/osprey/examples/wasm/wasi-shim.mjs`.

## Target-Neutral LLVM IR [WASM-TARGET-IR]

Osprey's textual IR contains no target triple or data layout; clang supplies
both. Osprey `int` remains `i64`. Heap handles round-trip through `i64`, so a
32-bit wasm pointer is zero-extended when boxed and truncated when recovered.
LLVM computes target-specific aggregate offsets.

## ILP32 Width Rules [WASM-TARGET-WIDTH]

Three paths require an explicit target-independent ABI:

1. String length and concatenation call `osp_strlen`, whose C implementation
   converts target `size_t` to Osprey `int` (`int64_t`).
2. Integer formatting uses `%lld`, because wasm32 `long` is 32-bit while Osprey
   `int` is 64-bit.
3. A returned `Result<T, E>` is repacked to the declared success-slot type so
   its discriminator and error-pointer offsets agree on both LP64 and ILP32.

ARC allocation masks also use the target's pointer stride: four bytes on wasm32 and eight on native 64-bit targets. Physical `i64` payload slots retain their eight-byte width; the mask identifies the pointer-bearing words within that layout.

## WASI Entry Point [WASM-ENTRY]

wasi-libc's command startup calls `__main_void`. The driver appends a thunk that
calls Osprey's `i32 @main()` and returns its status. The resulting module starts
through `_start` under wasmtime, Node's WASI implementation, or the browser
shim.

## Compile and Link Pipeline [WASM-TARGET-LINK]

The driver:

1. invokes clang with `--target=wasm32-wasip1 -O2 -c`;
2. locates the WASI sysroot from `OSPREY_WASI_SYSROOT`, `WASI_SDK_PATH`, or the
   supported platform paths. Its libraries must be in `lib/wasm32-wasip1`;
3. invokes `wasm-ld` with `crt1-command.o`, the program object,
   `libosprey_runtime_wasm_arc.a`, and wasi-libc.

`OSPREY_WASM_CC`, `OSPREY_WASM_LD`, and `OSPREY_WASM_RUN` override the clang,
linker, and runtime commands. Direct linking does not require clang's wasm
compiler-rt archive.

## Direct emitter [WASM-TARGET-DIRECT]

Remaining work is tracked in the [targets plan](../../plans/targets/compile-targets-and-code-generation.md#direct-wasm-target-wasm-target-direct).

`--target=wasm32-direct` produces the same kind of module as `wasm32` with no LLVM, clang, `wasm-ld` or WASI sysroot on the machine. It is a second target beside `wasm32`, not a replacement: the two rows of the target table ([TARGET-MODEL](Targets.md#target-description-target-model)) differ only in emitter and steps.

- `[WASM-TARGET-DIRECT-SAME]` **Same contract.** Every rule of this document that is not about LLVM IR, clang or `wasm-ld` applies unchanged: the triple, the width rules, the entry point, the browser host ABI, the capability checks, effect support, the memory backends and the host rules of [Verification](#verification). The two targets share `WASM_UNPORTABLE.txt`. A diagnostic names the target that was selected.
- `[WASM-TARGET-DIRECT-EMIT]` **Emitter.** The compiler writes the module's bytes itself, with `wasm-encoder`, from the lowered program ([TARGET-EMIT](Targets.md#emitter-contract-target-emit)). Each unit is one WebAssembly function. The lowered program's structured control flow ([TARGET-LOWERED-STRUCTURED](Targets.md#lowered-program-target-lowered)) becomes `block`, `loop` and `if` directly; the emitter rebuilds no control flow.
- `[WASM-TARGET-DIRECT-FEATURES]` **Features.** The module uses WebAssembly 1.0 and these standard features only: mutable globals, sign extension, non-trapping float-to-int, multi-value, bulk memory and tail calls. A call the lowered program marks as a tail call is `return_call` or `return_call_indirect`. Values live in linear memory ([WASM-TARGET-MEMORY](#memory-backend-wasm-target-memory)); the module uses no GC types, threads, exceptions, stack switching or 64-bit memory. The shipped runtime is compiled to the same set.
- `[WASM-TARGET-DIRECT-BOUNDARY]` **Unit boundary** ([TARGET-EMIT-BOUNDARY](Targets.md#emitter-contract-target-emit)). `int` is `i64` and `float` is `f64`. A heap value is an `i32` address in linear memory, zero-extended where the runtime's signature carries it as a 64-bit integer ([WASM-TARGET-IR](#target-neutral-llvm-ir-wasm-target-ir)). A call into the runtime follows the [C ABI for WebAssembly](https://github.com/WebAssembly/tool-conventions/blob/main/BasicCABI.md) that clang compiled the runtime to. Heap layouts are those of the lowered program at 32 pointer bits, which are the layouts the runtime reads.
- `[WASM-TARGET-DIRECT-RUNTIME]` **Runtime.** The runtime is the same C sources as `wasm32` uses, compiled and linked with wasi-libc once per memory backend when Osprey is released, and shipped with the compiler. Its content hash is part of every cache key. Nothing compiled is committed ([REPO-NO-ARTIFACTS]).
- `[WASM-TARGET-DIRECT-JOIN]` **One module.** The compiler joins the program and the shipped runtime itself. The result is one WASI command module with the imports and exports `wasm32` gives ([WASM-ENTRY](#wasi-entry-point-wasm-entry), [WASM-WEB-ABI](#browser-host-abi-wasm-web-abi)). It keeps only the runtime functions the program reaches, whether or not `wasm-opt` runs, so a program that does not use the browser bridge has no `osprey_web` imports. Two modules joined at instantiation are not a `--compile` output: no plain WASI host runs them.
- `[WASM-TARGET-DIRECT-INTERIM]` **Interim input.** Until the lowered program exists, the emitter (`src/toolchain/crates/osprey-wasm`) reads the IR text `wasm32` prints and rebuilds structure from it: `[WASM-TARGET-DIRECT-FLOW]` turns each function's control-flow graph into `block`, `loop` and `if` from its dominator tree, with no dispatch loop (Ramsey, "Beyond Relooper", ICFP 2022); a loop with two entries is a compiler error. `[WASM-TARGET-DIRECT-PASSES]` runs before writing: functions of at most 16 instructions are inlined, constants are folded and the branches they settle are removed, a function that ends by calling itself becomes a loop, functions unreachable from the entry point, globals, and exports are dropped, and a scalar slot whose address never escapes is a wasm local, not memory. Signed division by a power of two is a shift. These passes go when the lowered program carries the same facts.
- `[WASM-TARGET-DIRECT-VALID]` **Validation.** The compiler validates every module in process before it writes it. An invalid module is a compiler error that names the unit, never a file. Output hooks are checked by the same validator ([TARGET-HOOK-CHECK](Targets.md#output-hooks-target-hook)).
- `[WASM-TARGET-DIRECT-TEXT]` **Text form.** `--wat` prints the module as WebAssembly text. `--llvm` is an error on this target ([TARGET-MODEL-TEXT](Targets.md#target-description-target-model)).
- `[WASM-TARGET-DIRECT-NAMES]` **Origins.** The module's name section gives every function its Osprey name, so a trap names Osprey code. The emitter's map ([TARGET-EMIT-MAP](Targets.md#emitter-contract-target-emit)) gives each code offset its origin. `--debug` stays rejected ([DebugArtifacts](DebugArtifacts.md)).
- `[WASM-TARGET-DIRECT-OPT]` **Optimiser.** `wasm-opt` runs on the module by default. It is not required: when it is not found the module is still written, with this warning on every build: `warning: 'wasm-opt' was not found, so this WebAssembly is NOT optimised. Install Binaryen to optimise it.`
- `[WASM-TARGET-DIRECT-RUN]` **Run.** `--run` executes the module in an engine built into `osprey`, with no external runner, and with the stack depth of [WASM-TARGET-NODE](#verification). Compiling and running need nothing but `osprey`: Node is only a second host that CI tests the module under, never a tool the user needs.
- `[WASM-TARGET-DIRECT-PROOF]` **Proof.** The emitter has its own translator to Lean, its own figure and its own floor ([PROOF-GUARD-EMITTER](../tooling/ProofGuard.md#emitters-and-targets-proof-guard-emitter)). The figure is about the module the emitter wrote, before `wasm-opt`, as the `ir` figure is about LLVM IR before clang.
- `[WASM-TARGET-DIRECT-VERIFY]` **Verification.** The corpus runs under `wasm32-direct` against the native goldens in the CI `wasm` job, once with `wasm-opt` and once without. A differential test holds `wasm32` and `wasm32-direct` to the same bytes of output for every program both accept.

### Why direct wasm [WASM-TARGET-DIRECT-WHY]

A browser compiler, a script runner and a one-file install all mean running a program with no other tool on the machine. WebAssembly runs the same module in browser and host runtimes. Sources were checked on 2026-12-04.

- **Not QBE.** It writes assembly and still needs `cc` ([QBE](https://c9x.me/compile/)). It has no wasm output, four base types and no aggregates ([IL reference](https://c9x.me/compile/doc/il.html)), and its author scopes it to "amateur language designers" ([QBE vs LLVM](https://c9x.me/compile/doc/llvm.html)).
- **Not Cranelift IR.** It cannot emit wasm ([wasmtime#2566](https://github.com/bytecodealliance/wasmtime/issues/2566), open since 2021). Wasmtime lists no supported 32-bit host platforms ([platform support](https://docs.wasmtime.dev/stability-platform-support.html)) and no aggregate or pointer types ([compared to LLVM](https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/docs/compare-llvm.md)). Osprey still gets its hardening, because Wasmtime compiles the emitted wasm with it ([cranelift.dev](https://cranelift.dev/)).
- **Continuations.** Stack switching supports one-shot continuations ([explainer](https://github.com/WebAssembly/stack-switching/blob/main/proposals/stack-switching/Explainer.md)). Multishot remains deferred under [MULTI-DEFERRED](../language/0017-AlgebraicEffects.md#multiplicity--multi-axis). [Wasm 3.0](https://webassembly.org/news/2025-09-17-wasm-3.0/) standardises the direct target’s tail calls.
- **Safety and proof.** Modules are validated and sandboxed, with no undefined behaviour ([core spec](https://webassembly.github.io/spec/core/intro/introduction.html), [Wasmtime security](https://docs.wasmtime.dev/security.html)). A mechanised semantics exists ([WasmCert-Coq](https://github.com/WasmCert/WasmCert-Coq)), so a Lean model of the emitted subset is tractable ([WASM-TARGET-DIRECT-PROOF]).
- **Tools.** [`wasm-encoder`](https://github.com/bytecodealliance/wasm-tools/tree/main/crates/wasm-encoder) is a pure-Rust writer. [Binaryen](https://github.com/WebAssembly/binaryen)'s `wasm-opt` is the optional optimiser; the release ships a pinned, checksum-verified executable and never commits it.
- **Embedded stays on LLVM** ([TARGET-EMBEDDED](EmbeddedTargets.md)). Nothing else has 32-bit ARM, Clang's `nonblocking` effect or RealtimeSanitizer. Interpreted wasm on a device ([Wasmi](https://github.com/wasmi-labs/wasmi), [Wasmtime minimal](https://docs.wasmtime.dev/examples-minimal.html)) runs control code, not audio.
- **Costs accepted.** The emitter needs a target-neutral lowered program ([TARGET-LOWERED](Targets.md#lowered-program-target-lowered)). Wasmtime adds megabytes to `osprey`. Cranelift-run wasm is slower than LLVM `-O2`, so release builds stay on LLVM.

## Portable Runtime Archive [WASM-TARGET-RUNTIME]

`make _runtime_wasm` builds `libosprey_runtime_wasm_arc.a` and `libosprey_runtime_wasm_ownership.a` in `src/toolchain/compiler/bin/`. Both use the portable runtime units and ownership shims. Static archive members are linked on
demand, so a command-line program that does not use the browser bridge has no
`osprey_web` imports.

## Browser Host ABI [WASM-WEB-ABI]

The optional browser bridge passes NUL-terminated UTF-8 messages, conventionally
JSON, across a coarse event/render boundary. Osprey declares:

```osprey
extern fn osprey_web_render(message: string) -> int
extern fn osprey_web_command(message: string) -> int
```

`src/toolchain/compiler/runtime/web_runtime.c` imports `render(pointer)` and
`command(pointer)` from the `osprey_web` import module. The host must decode the
message synchronously; each Osprey wrapper returns status `0`.

A program may define the event entry point:

```osprey warns=unused-parameter
fn osprey_web_dispatch(message: string) = 0
```

The linker always exports `osp_alloc` and `osp_release`. When the dispatcher exists, it also
exports `osprey_web_dispatch`. For projects, the driver discovers the flattened
mangled function and emits a stable forwarding thunk. The host owns each message
buffer it allocates with `osp_alloc`: it refreshes its view of `memory.buffer`,
copies the NUL-terminated UTF-8 bytes, calls `osprey_web_dispatch(pointer)`, and
releases the buffer with `osp_release(pointer)` once the call returns (`osprey_web_dispatch`
borrows `message`; if Osprey retains it internally, ARC keeps the allocation
alive until its last internal owner drops). Release each non-zero pointer returned
by `osp_alloc` exactly once (a second release can free a newer allocation that
reused the same address); `osp_release(0)` is a safe no-op. At the JavaScript
boundary the `i64` allocation size and dispatcher status use `BigInt`;
`osp_release` takes the `i32` buffer pointer returned by `osp_alloc`.

Modules with a browser dispatcher retain their initialized globals after the WASI entry returns, so later events can read application state. The dispatcher must handle its own effects; a handler installed only during `main` cannot satisfy a later browser call. The compiler validates that the dispatcher and both browser imports have the signature `(string) -> int` and rejects incompatible signatures before emission.

## FerroUI in a page [FERROUI-WASM]

A program that uses [`@osprey/ferroui`](../../../src/osprey/packages/ferroui/NOTICE.md) runs in a web page, painted by FerroUI's own browser platform.

- **The program.** `wasm32-direct` accepts the package's externs (the `ferroui-imports` capability). Each `ferro_*` extern is a function import of the module `ferroui`, after the runtime's imports. The package's `osprey_ffi_*` cells come from the runtime module (`ffi_runtime.c`). A module with FerroUI imports also exports its function table (`__indirect_function_table`) and `osp_alloc`.
- **FerroUI.** `make ferroui-browser` builds FerroUI's C library for the browser, from FerroUI's source at the pin in `scripts/ferroui-capi-version`, with FerroUI's own Emscripten build. Emscripten's wasm-bindgen mode publishes no raw C export, so `scripts/wasm/ferroui-abi.mjs` generates one wasm-bindgen export, `capi_<function>`, for every function of the package's `abi.osp`. FerroUI's `headless` and `capture` areas are left out.
- **The host.** [`ferroui-host.mjs`](../../../src/osprey/examples/wasm/ferroui-host.mjs) `mountFerroUi(wasm, { hostId, write })` loads FerroUI and the signature table `ferroui-abi.json`, then instantiates the program. The program and FerroUI each keep their own memory:
  - Numbers pass through unchanged.
  - Strings, and buffers followed by a `length` or `units` parameter, are copied across; buffers are copied back after the call.
  - A callback becomes a wasm function in FerroUI's table that calls the program's table entry.
  - Opaque user data (`data`, `userData`) passes through unchanged.
- **What it refuses.** The host never lets FerroUI read or write the program's memory. A call is refused by name when it passes any other non-null pointer (an out-parameter or a structure), keeps a borrowed buffer, or returns a pointer into FerroUI's memory.
- **Startup.** FerroUI's `ferro_app_run` owns no loop in a page, so the host stands in for it. It starts hosted mode and creates a browser view in the element `hostId` (`FERRO_VIEW_BROWSER`). Then it calls the program's start callback, and the frames the program commits to root 0 go into that view.
- **Windows.** A page has no windows. Frames the program commits to root 0 go into the view, and a frame's top-level `Window` is unwrapped: its children become the view's content. The window's own attributes and events are dropped.
- **Events.** A C callback must terminate ([ERR-DEADLINE]), so the program's FerroUI dispatcher only records the tag. After the callbacks of one turn return, the host calls the program's `osprey_web_dispatch` ([WASM-WEB-ABI]) once. The dispatcher answers the recorded tags and draws the next frame. [`examples/wasm/ferroui`](../../../src/osprey/examples/wasm/ferroui/host.ospml) runs a counter this way, its view written in every syntax.
- **One page per run.** Two copies of FerroUI cannot share a page, so the playground mounts each run in a frame of its own and removes it before the next.
- **The library.** `_ferroui_library` in the website's Makefile supplies the library that matches the checkout: the one in place, else the artifact of a deploy from `main` with the same inputs, else a build. The website's tests need it and fail without it.
- **FerroUI's page scripts** reach FerroUI's module (its GL object and its memory) through `FerroExports.attach`, which the host calls before anything runs. FerroUI's function table is not a module export, so the library publishes it as `osprey_ferroui_table`.

## Osprey Native in a page [FERROUI-WASM-NATIVE]

The playground opens on [Orrery](../../../src/osprey/examples/wasm/orrery/main.ospml), an [Osprey Native](https://github.com/Nimblesite/osprey-native) application, from the release pinned in `scripts/ci/fetch-flosprey.sh`. Its host, [`host.ospml`](../../../src/osprey/examples/wasm/orrery/host.ospml), writes each view as one FerroUI frame through `@osprey/ferroui-native`, and a timer delivers the display frames. The `main` a reader sees is the program's: it hands the whole application to the host's `showInPage`. The host keeps the state between the page's events ([MODULES-HOST-SOURCE](../language/0025-ModulesAndNamespaces.md#host-source-modules-host-source)).

[PLAYGROUND-ENTRY-POINT] The code on show in the playground holds the entry point of every example, in every syntax: `main` in ML, Dart, Default and Python, and a `-main` that the file calls in Clojure. No file the reader cannot see has one. `tests/entry-points.spec.js` of the website holds every example to it.

[FERROUI-WASM-SCENE] `@osprey/ferroui-native` draws no scenes yet, so [`painter.ospml`](../../../src/osprey/examples/wasm/orrery/painter.ospml) registers a FerroUI control that paints them: rectangles, discs, strips and text, from the back layer to the front. Sprites and free paths are not painted yet. The controls keep their height at the bottom of the page and the whole scene fits the room they leave, so the page never scrolls.

## Target Capability Checking [WASM-TARGET-CAPABILITIES]

Child processes are outside the portable `wasm32-wasip1` target contract. Its [WASI Preview 1 interface](https://github.com/WebAssembly/WASI/blob/fae981bae14809d91f9bc2d63852d461f331d161/preview1/witx/wasi_snapshot_preview1.witx) has no operation to start or wait for a child process. The compiler permanently rejects `spawnProcess`, `awaitProcess`, `killProcess` and `cleanupProcess` on this target.

Before emission, the compiler checks the complete program for unsupported target constructs, including inside otherwise unused helper functions. `--check`, `--compile`, `--run`, and `--llvm` enforce the same rules. Diagnostics name `wasm32`, the offending operation or construct, and the unavailable capability. Native debugger and profiler flags are rejected for this target, including with `--check` and `--llvm`.

Process APIs, built-in HTTP/WebSocket operations, terminal APIs, and arbitrary host FFI are rejected at compile time. Fibers, channels, `select`, `yield`, `fiberDone` and `sleep` are supported ([CONCURRENCY-WASM](../language/0011-LightweightFibersAndConcurrency.md#fibers-on-wasm32-concurrency-wasm)); `fiber_set_deterministic_mode` stays a rejected foreign import, since wasm32 is always sequential. Effect constructs require the capabilities specified by [MULTI-WASM](../language/0017-AlgebraicEffects.md). Runtime-provided browser bridge imports remain supported. File, random, and input operations use their portable runtime implementations; access still depends on the WASI host. An unavailable capability must produce a compile error, never a link-time surprise. Removing a rejection requires a working runtime implementation and target tests.

## Diagnostics [WASI-LIBC-ABI]

WASI accepts `extern fn perror(message: string) -> Unit` for diagnostics. The compiler checks its signature before emission. Other libc symbols are rejected, including process-terminating imports ([FAILURE-EXPLICIT]).

## Effect Support [WASM-TARGET-EFFECTS]

Effect meaning is target-independent. WASM supports static discharge and value dispatch. Multishot is deferred ([MULTI-DEFERRED](../language/0017-AlgebraicEffects.md#multiplicity--multi-axis)). A `once` continuation is rejected before linking. The [target error model](../../plans/safety/error-model.md) adds `try` and exact-once abort cleanup without continuation capture, and fiber deadlines using the WASI monotonic clock and `poll_oneoff`.

[The effects plan](../../plans/safety/algebraic-effects-and-structured-concurrency.md) records the remaining continuation work. A `once` continuation still waits for the target's one-shot stack primitive and is rejected by name until then.

## Memory Backend [WASM-TARGET-MEMORY]

WebAssembly defaults to ARC. The managed archive contains `memory_arc.c`, target-width allocation metadata and ownership shims for runtime units that create or retain managed children. Explicit `--memory=arc` selects the same backend. `--memory=gc` is rejected before linking, including with `--check` and `--llvm`; the compiler does not substitute another backend for it.

Programs accepted under `--memory=ownership` link `libosprey_runtime_wasm_ownership.a`.

The native conservative collector is not in `WASM_RT_SRC`: it depends on native
stack/register/data-segment scanning, `setjmp`, and pthread synchronization.
Osprey also does not emit WebAssembly-GC reference types; its values live in
ordinary wasm linear memory.

## Verification

- `cargo test --manifest-path src/toolchain/Cargo.toml -p osprey-cli wasm::tests`
- `make -C src/toolchain/website wasm`
- It compiles the playground's samples, `hello` and `studio`, in every syntax. Each passes `wasm-validate`, and prints its `.expectedoutput` under `scripts/wasm/wasm-smoke.mjs` and `scripts/wasm/wasm-browser-smoke.mjs`.
- `make _test_wasm_goldens` runs the pointer-ownership regression, then the 213-golden ARC corpus with zero live allocations.

The CI `wasm` job runs the validate, Node-WASI, browser-shim, and golden-harness
checks with a pinned WASI sysroot.

Every check that *runs* a module under `node:wasi` requires **Node 24 or newer**.
Before 24 that host caches the module's memory backing store when the instance starts and never
refreshes it after `memory.grow`, so each WASI call a growing module makes
afterwards touches freed memory: on x86_64 a SIGSEGV inside node — no stderr, no
wasm trap — and where the stale page is still mapped, the module's output is
silently dropped instead. A twelve-line hand-written module that writes, grows
and writes again reproduces it, so the constraint is the host's, not this
target's. `scripts/wasm/wasm-browser-smoke.mjs` reads the memory afresh per call and
runs on any supported Node, which is what makes it a second, independent oracle
rather than a copy of the first.

**`[WASM-TARGET-NODE]`** A wasm32 program recurses as deep as a native one on either host. The host's own stack for compiled wasm frames is not the module's 8 MiB shadow stack: wasmtime's default of 512 KiB and V8's on an 8 MiB main thread both trapped at a few thousand frames, on the main thread and in every fiber, which run on it ([CONCURRENCY-WASM](../language/0011-LightweightFibersAndConcurrency.md#fibers-on-wasm32-concurrency-wasm)). `osprey --run` passes wasmtime `-W max-wasm-stack=6291456` (6 MiB: at 4 MiB a 70,000-frame recursion of `wasm32-direct` trapped on arm64, #823), and `scripts/wasm/wasm-smoke-support.mjs` runs the module on a Node worker thread with a 256 MiB stack.

The version rule lives in exactly one place:
`scripts/wasm/wasm-smoke.mjs` re-executes itself under a sound interpreter when the
one it was started with is too old — `OSPREY_NODE` when set, else the newest
qualifying `~/.nvm` install — and fails with the defect's own explanation only
when no such interpreter exists. Every caller therefore invokes a plain `node`:
the `Makefile` targets, the CI workflow, `src/toolchain/crates/run_test_corpus.sh` and
osprey-cli's wasm end-to-end test carry no version logic of their own, so none
of them can drift from this one. A relaunched child is marked in its
environment, so a second too-old hop fails loudly rather than recursing.
