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

The wasm runtime includes strings, persistent collections, JSON, file operations, random/input, test and coverage hooks, the effect-handler stack, profiler stubs, and the browser host bridge. It includes fibers and channels, which run on the one WASI thread in spawn order ([CONCURRENCY-WASM](../language/0011-LightweightFibersAndConcurrency.md#fibers-on-wasm32-concurrency-wasm)). It excludes sockets, HTTP/WebSocket, process APIs, terminal APIs, and general FFI. Effect semantics and capability requirements are defined in [Algebraic Effects](../language/0017-AlgebraicEffects.md); shipped backend support is tracked in [plan 0016](../../plans/0016-algebraic-effects-and-handlers.md). The compiler rejects unavailable capabilities before LLVM emission or linking.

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

Status: specified, not built ([plan 0055](../../plans/0055-targets.md#direct-wasm-target-wasm-target-direct)).

`--target=wasm32-direct` is a second WebAssembly target beside `wasm32`. It does not replace it. Both are rows of the target table ([TARGET-MODEL](Targets.md#target-description-target-model)) with the same platform and a different emitter.

- **Same contract.** The entry point, width rules, browser host ABI, capability checks, effect support, memory backends and goldens of this document apply unchanged. The two targets share `WASM_UNPORTABLE.txt`.
- **No LLVM.** The compiler writes the module's bytes itself from the lowered program ([TARGET-EMIT](Targets.md#emitter-contract-target-emit)). No clang, `wasm-ld` or WASI sysroot is needed on the user's machine.
- **Runtime.** The runtime is the same C sources, compiled to WebAssembly when Osprey is released and shipped with the compiler. Nothing compiled is committed ([REPO-NO-ARTIFACTS]).
- **`[WASM-TARGET-DIRECT-OPT]` Optimiser.** `wasm-opt` runs on the module by default. It is not required: when it is not found the module is still written, with this warning on every build: `warning: 'wasm-opt' was not found, so this WebAssembly is NOT optimised. Install Binaryen to optimise it.`
- **Run.** `--run` executes the module in an engine built into `osprey`, with no external runner.
- **Verification.** The corpus runs under `wasm32-direct` against the native goldens in the CI `wasm` job, and a differential test holds `wasm32` and `wasm32-direct` to the same bytes of output for every program both accept.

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

```osprey
fn osprey_web_dispatch(message: string) -> int = 0
```

The linker always exports `osp_alloc`. When the dispatcher exists, it also
exports `osprey_web_dispatch`. For projects, the driver discovers the flattened
mangled function and emits a stable forwarding thunk. The host allocates a
NUL-terminated message with `osp_alloc`, refreshes its view of `memory.buffer`,
copies the bytes, and calls the exported dispatcher. At the JavaScript boundary
the `i64` allocation size and dispatcher status use `BigInt`.

Modules with a browser dispatcher retain their initialized globals after the WASI entry returns, so later events can read application state. The dispatcher must handle its own effects; a handler installed only during `main` cannot satisfy a later browser call. The compiler validates that the dispatcher and both browser imports have the signature `(string) -> int` and rejects incompatible signatures before LLVM emission.

## Target Capability Checking [WASM-TARGET-CAPABILITIES]

Child processes are outside the portable `wasm32-wasip1` target contract. Its [WASI Preview 1 interface](https://github.com/WebAssembly/WASI/blob/fae981bae14809d91f9bc2d63852d461f331d161/preview1/witx/wasi_snapshot_preview1.witx) has no operation to start or wait for a child process. The compiler permanently rejects `spawnProcess`, `awaitProcess` and `cleanupProcess` on this target.

Before LLVM emission, the compiler checks the complete program for unsupported target constructs, including inside otherwise unused helper functions. `--check`, `--compile`, `--run`, and `--llvm` enforce the same rules. Diagnostics name `wasm32`, the offending operation or construct, and the unavailable capability. Native debugger and profiler flags are rejected for this target, including with `--check` and `--llvm`.

Process APIs, built-in HTTP/WebSocket operations, terminal APIs, and arbitrary host FFI are rejected at compile time. Fibers, channels, `select`, `yield`, `fiberDone` and `sleep` are supported ([CONCURRENCY-WASM](../language/0011-LightweightFibersAndConcurrency.md#fibers-on-wasm32-concurrency-wasm)); `fiber_set_deterministic_mode` stays a rejected foreign import, since wasm32 is always sequential. Multi-shot (`many`) continuations are always available and are never rejected ([WASM-TARGET-EFFECTS-MANY](#multi-shot-continuations-wasm-target-effects-many)); other effect constructs require the capabilities specified by [MULTI-WASM](../language/0017-AlgebraicEffects.md). Runtime-provided browser bridge imports remain supported. File, random, and input operations use their portable runtime implementations; access still depends on the WASI host. An unavailable capability must produce a compile error, never a link-time surprise. Removing a rejection requires a working runtime implementation and target tests.

## Fatal Diagnostics [WASI-LIBC-ABI]

The WASI target also accepts `extern fn perror(message: string) -> Unit` and `extern fn abort() -> Unit`. The compiler checks these exact signatures before LLVM emission. wasi-libc supplies both functions: `perror` writes a diagnostic to standard error, and `abort` terminates execution with a trap. Their `Unit` return types follow [FFI-UNIT-RETURN](0019-ForeignFunctionInterface.md#unit-returns-ffi-unit-return).

This is a closed set of libc imports. Other libc symbols remain compile errors under [WASM-TARGET-CAPABILITIES].

## Effect Support [WASM-TARGET-EFFECTS]

Effect meaning is target-independent. Validated static discharge, value dispatch and control continuations obey [STAGE-WASM and MULTI-WASM](../language/0017-AlgebraicEffects.md). The compiler checks the residual program against available backend capabilities. Multi-shot continuations are supported in full. A `once` continuation outside every `many` region reports the operation and missing capability before linking; no effect acquires a different meaning on wasm32.

### Multi-shot continuations [WASM-TARGET-EFFECTS-MANY]

wasm32 fully supports multi-shot (`many`) continuations ([MULTI-WASM-MANY](../language/0017-AlgebraicEffects.md#multiplicity-on-wasm32--multi-wasm)). The compiler rewrites every region whose continuation a `many` handler captures into ordinary closures before any target is chosen, so the wasm32 module contains no stack switching and no thread for it. The capability check therefore MUST accept every `many` operation and every effect a `many` region captures, and the module MUST print the same bytes as the native build.

`[CI-MULTISHOT-WASM]` This is enforced, not assumed. Three checks are part of the required `CI` job and none may be skipped, filtered or made optional:

- The corpus run under `OSPREY_TARGET=wasm32` executes every program that declares a `many` operation and compares it with the same golden as GC and ARC. A `many` program in a wasm32 skip list fails the build.
- `src/toolchain/crates/osprey-cli/tests/staged_multiplicity.rs` builds a `many` program for wasm32 and fails if the capability check rejects it.
- The emitted LLVM for a `many` region contains no coroutine or thread runtime call.

[Plan 0016](../../plans/0016-algebraic-effects-and-handlers.md) records the remaining continuation work. A `once` continuation outside every `many` region still waits for the target's one-shot stack primitive and is rejected by name until then.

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
- `wasm-validate src/osprey/examples/wasm/build/hello.wasm`
- `node scripts/wasm/wasm-smoke.mjs src/osprey/examples/wasm/build/hello.wasm src/osprey/examples/wasm/hello.expectedoutput`
- `node scripts/wasm/wasm-browser-smoke.mjs src/osprey/examples/wasm/build/hello.wasm src/osprey/examples/wasm/hello.expectedoutput`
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

**`[WASM-TARGET-NODE]`** A wasm32 program recurses as deep as a native one on either host. The host's own stack for compiled wasm frames is not the module's 8 MiB shadow stack: wasmtime's default of 512 KiB and V8's on an 8 MiB main thread both trapped at a few thousand frames, on the main thread and in every fiber, which run on it ([CONCURRENCY-WASM](../language/0011-LightweightFibersAndConcurrency.md#fibers-on-wasm32-concurrency-wasm)). `osprey --run` passes wasmtime `-W max-wasm-stack=4194304`, and `scripts/wasm/wasm-smoke-support.mjs` runs the module on a Node worker thread with a 256 MiB stack.

The version rule lives in exactly one place:
`scripts/wasm/wasm-smoke.mjs` re-executes itself under a sound interpreter when the
one it was started with is too old — `OSPREY_NODE` when set, else the newest
qualifying `~/.nvm` install — and fails with the defect's own explanation only
when no such interpreter exists. Every caller therefore invokes a plain `node`:
the `Makefile` targets, the CI workflow, `src/toolchain/crates/run_test_corpus.sh` and
osprey-cli's wasm end-to-end test carry no version logic of their own, so none
of them can drift from this one. A relaunched child is marked in its
environment, so a second too-old hop fails loudly rather than recursing.
