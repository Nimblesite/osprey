# Compile targets and code generation

**Open issues:** [#537](https://github.com/Nimblesite/osprey/issues/537) wasm32: false deadlock on `await` · [#202](https://github.com/Nimblesite/osprey/issues/202) Node WASI host abort on `stress.test.ospml` · [#519](https://github.com/Nimblesite/osprey/issues/519) Windows has no shell-free builtins · [#493](https://github.com/Nimblesite/osprey/issues/493) Windows filesystem builtins · [#492](https://github.com/Nimblesite/osprey/issues/492) Windows HTTPS has no trust store · [#228](https://github.com/Nimblesite/osprey/issues/228) no Windows parity suite for process failure · [#487](https://github.com/Nimblesite/osprey/issues/487) linux-arm64 release archive · [#565](https://github.com/Nimblesite/osprey/issues/565) performance umbrella: real-time audio · [#508](https://github.com/Nimblesite/osprey/issues/508) ARC record update allocates per iteration · [#512](https://github.com/Nimblesite/osprey/issues/512) lambda passed to an inlined Result bind is heap-allocated · [#516](https://github.com/Nimblesite/osprey/issues/516) GC lookup and pthread checks take 60% of CPU · [#645](https://github.com/Nimblesite/osprey/issues/645) GCC calls a helper for every signed add · [#517](https://github.com/Nimblesite/osprey/issues/517) `listAppend` on a dead accumulator copies · [#511](https://github.com/Nimblesite/osprey/issues/511) expose O(1) `listDrop`/`listSlice` · [#566](https://github.com/Nimblesite/osprey/issues/566) overfitting umbrella · [#317](https://github.com/Nimblesite/osprey/issues/317) inferred structural-row formatting crashes · [#320](https://github.com/Nimblesite/osprey/issues/320) partial collection comparison segfaults · [#283](https://github.com/Nimblesite/osprey/issues/283) closure passed to a generic function is "still generic" · [#329](https://github.com/Nimblesite/osprey/issues/329) `Facts.get` workflow fails generic-closure codegen · [#340](https://github.com/Nimblesite/osprey/issues/340) recursive function awaiting a Fiber parameter fails codegen · [#288](https://github.com/Nimblesite/osprey/issues/288) compiler hangs on a forward module reference

Contract: the [target model](../../specs/compiler/Targets.md) ([TARGET]), [WASM-TARGET-CAPABILITIES], [IOS-TARGET-CAPABILITIES], [IOS-HOST-ABI], [SYMEX-CORPUS], [spec 0034 GPU computation](../../specs/runtime/0034-GPUComputation.md), [spec 0037 arithmetic effects](../../specs/language/0037-ArithmeticEffects.md), [performance gate](../../specs/ecosystem/PerformanceGate.md), [GC heap layout](../../specs/compiler/0018-MemoryManagement.md#tracing-heap-layout-mem-backends-gc-heap), [embedded targets](../../specs/compiler/EmbeddedTargets.md) and the [graphics contract](../../../src/osprey/examples/graphics/README.md).

Goal: every program in `src/osprey/tests/` and `src/osprey/examples/` runs on every target, the generated code meets the performance gate, and the GPU, embedded, JavaScript and .NET targets land behind one typed program. The three `src/osprey/tests/*_UNPORTABLE.txt` manifests are the corpus acceptance: a row leaves only when the program works on that target, and `src/toolchain/crates/run_test_corpus.sh` fails on any other change to them.

## Target model and emitters [TARGET-PLAN]

Contract: [Targets](../../specs/compiler/Targets.md). This restructure comes first: every later target in this plan lands on it. Each step is test-first and changes no output byte ([TARGET-VERIFY]).

- [ ] Remove the conventions `ast.td` needs because typeDiagram cannot say these things, by adding them to typeDiagram: documentation comments on types, fields and variants (today `#` comments, which its parser discards); fixed-width integers (`u32`); tuples; boxed fields; derives, the default variant and field visibility for Rust (today `#:` lines); and `alias` and `function` as field names (today written `alias_`, `function_`). Until then `typediagram --to rust` cannot produce this model and the generator reads the file line by line. Check: `typediagram --to rust src/toolchain/schemas/ast.td` equals `model.rs` and the script is deleted.
- [ ] [TARGET-CAPS] Capabilities are read from the target's row (`Target::has`). Run the corpus on `wasm32`, `ios-sim` (or `macos`) and an Android target and confirm the three `*_UNPORTABLE.txt` manifests and their diagnostics are unchanged.
- [ ] Split the backend: typed program → lowered program, declared in typeDiagram, with structured control flow, closure conversion, ADT layout, the effect operation table, fiber and channel operations, resumable regions, memory operations, per-function calling convention and every runtime import made explicit [TARGET-LOWERED]. Check: LLVM output stays byte-identical across the corpus.
- [ ] Move the LLVM emitter behind the emitter contract: lowered program in, output units and the origin map out [TARGET-EMIT]. Check: debug information, coverage and profiles read the map and their tests are unchanged.
- [ ] Units and boundaries: every function and every hookable expression is emitted as a unit, and the LLVM emitter publishes its boundary representation [TARGET-EMIT-REGION], [TARGET-EMIT-BOUNDARY]. Check: a test replaces one unit's output with an equal hand-written unit through the internal seam and the program's bytes of output are unchanged. This is the allowance output hooks need; no hook syntax is built here.
- [ ] Proof coverage per emitter [PROOF-COVERAGE-EMITTER](../../specs/tooling/ProofCoverage.md#emitters-and-targets-proof-coverage-emitter): `proof-coverage repo` reads the emitters from the target table, the coverage row gains the emitter field, `proof-coverage-sum` prints one `TOTAL EMITTED <emitter>` row each, and the completeness check compares the translator's rows with the emitter's map. Check: the `ir` figure and floor are unchanged to the hundredth; a test emitter with no floor scope fails; a unit missing from the rows fails.
- [ ] `[target.<name>]` profiles in `osprey.toml` [TARGET-PROFILE]. Check: a profile that sets an unknown key, an unknown base or `unsafe` is a manifest error naming it.
- [ ] Closed-front test: a script fails when a change that adds a target touches the parser, checker, expander or lowering crates [TARGET-ADD-CLOSED].
- [ ] Proofs, with Osprey's proof kernel: the lowering's origin map composes with expansion origins; every unit has one entry and one exit; the width rules of [WASM-TARGET-WIDTH] hold in the lowered program.

## Targets outside this repository [TARGET-EXTERNAL]

Not started. It follows the lowered-program model and the emitter contract above.

- [ ] Read whole target rows from `[target.<name>]` in a manifest and merge them into the table [TARGET-EXTERNAL-DATA]. Check: a platform declared only in a test project compiles with a shipped emitter, and no file in the compiler changed.
- [ ] Generate the emitter messages from the lowered-program model and run a package's emitter or step under the shared runner [TARGET-EXTERNAL-EMITTER] [EXPAND-SHARED]. Check: a test emitter in a package produces the native goldens; deslop reports no second process runner.
- [ ] Version check, root-named packages, lock-file hash and the unverified-output note [TARGET-EXTERNAL-VERSION] [TARGET-EXTERNAL-NAMED] [TARGET-EXTERNAL-PROOF]. Check: each refusal in [TARGET-VERIFY] has a test.
- [ ] Ship the conformance run for external emitters [TARGET-EXTERNAL-CONTRACT]. Check: it fails a deliberately non-deterministic test emitter.

## Direct wasm target [WASM-TARGET-DIRECT]

Contract: [the direct emitter](../../specs/compiler/0022-WebAssemblyTarget.md#direct-emitter-wasm-target-direct); the reasoning is [WASM-TARGET-DIRECT-WHY](../../specs/compiler/0022-WebAssemblyTarget.md#why-direct-wasm-wasm-target-direct-why). The LLVM `wasm32` target stays as it is.

- [ ] The wasm emitter, written against [TARGET-EMIT] with `wasm-encoder`, using only the features of [WASM-TARGET-DIRECT-FEATURES] and validating every module before writing it [WASM-TARGET-DIRECT-VALID]. Check: the corpus matches the native goldens under ARC and ownership; the CI `wasm` job runs it; the differential test against `wasm32` passes; a test feeds the validator a broken unit and gets the compiler error, not a file. Progress: `src/toolchain/crates/osprey-wasm` reads the interim IR text [WASM-TARGET-DIRECT-INTERIM] and validates every module. Of the 136 corpus programs with goldens that `wasm32` accepts, 110 compile and 107 print the same bytes as `wasm32` under ARC; the other three differ only by random temp-file names or compiler notes `--run` prints. Status: the whole corpus through the CLI (`OSPREY_CORPUS_PART=programs OSPREY_TARGET=wasm32-direct zsh src/toolchain/crates/run_test_corpus.sh arc`) gave 227 of 279 goldens (floor 278) on a binary built before the overflow, `half` and `roundeven` fixes below.
  - [ ] Rerun the corpus on `wasm32-direct` under ARC with the current binary, then fix each program still failing. The 27 programs (both flavors of most) that failed on the older binary: `core/arithmetic/{boundary_error_stress,result_chain_unary_stress}`, `core/collections/{list_map_filter_sort,shared_field_list_recursion}`, `core/foundations/checks`, `core/gpu/{kernel_frontier,stress}`, `effects/staged/{reactive_signals,signal_snapshot_signature,std_signals}`, `modules/module_effect_records`, `regressions/basics/functional/forwarded_callbacks`, `regressions/basics/games/space_trader`, `regressions/basics/json/json_typed_values`, `regressions/basics/math/math_builtins`, `regressions/basics/types/{contextual_records,record_update_basic,recursive_generic_specialization,sized_floats,sized_integers,sized_integers_fibers}`, `regressions/effects/static_discharge`, `regressions/fiber/fiber_showcase`, `regressions/issues/{signal_refresh_call_argument,signal_refresh_field_on_call}`. Check: 278 or more goldens pass, the floor in `run_test_corpus.sh`.
  - [ ] The same corpus under `--memory=ownership`.
  - [ ] Add the `wasm32-direct` corpus run to the CI `wasm` job, with `make _runtime_wasm_direct` (it needs `llvm-nm` and `wasm-ld` on the runner).
  - [ ] The differential test that holds `wasm32` and `wasm32-direct` to the same bytes of output for every program both accept [WASM-TARGET-DIRECT-VERIFY]. The scratch run reached 107 of 110 identical, the three differing only by random temp-file names or compiler notes.
  - [ ] Run the joined module under the browser shim (the join item's last owed check).
  - [ ] Bring `osprey-wasm` under the code rules: `parse.rs` (725 lines) and `body.rs` (542) are over 500 lines, and many functions are over 20 lines.
  - [ ] Add an `osprey-wasm-direct` column to `src/toolchain/benchmarks/run.sh` so the speed parity recorded below is held by the benchmark run, not a scratch script.
  - [ ] Saturating arithmetic without `i128` in the shared codegen (`osprey-codegen/src/arithmetic.rs`): `llvm.{s,u}{add,sub}.sat` and an overflow-checked multiply clamped by sign, faster on every target. A first version was written and withdrawn unverified; owed: the change, then the corpus under GC, ARC, ownership, `wasm32` and `wasm32-direct`.
- [ ] Shrink the joined module: the hello tour is 91,950 bytes against `wasm32`'s 60,146, because the runtime module's libc functions arrive whole. Check: within 10% of `wasm32` for the hello tour.
- [ ] Read the lowered program instead of the IR text [WASM-TARGET-DIRECT-INTERIM] once [TARGET-LOWERED] exists, deleting `parse.rs`, the control-flow reconstruction and whichever passes the lowered program makes redundant.
- [ ] `--wat`, the name section and the origin map [WASM-TARGET-DIRECT-TEXT] [WASM-TARGET-DIRECT-NAMES]. Check: `--llvm` on `wasm32-direct` and `--wat` on `wasm32` are errors; a trapping fixture's trace names the Osprey function.
- [ ] The WebAssembly translator to Lean in the IR-to-Lean package, the gates that prove emitted WebAssembly and the `wasm` floor [PROOF-COVERAGE-EMITTER-FLOOR]. Check: the emitter does not merge until its figure is at least the `ir` floor of that day [PROOF-COVERAGE-EMITTER-ENTRY]; `verify-threshold-ratchet.mjs` covers the new scope.
- [ ] `wasm-opt` by default, found at build time [WASM-TARGET-DIRECT-OPT]. Check: a test with it present and a test with it absent, the second asserting the exact warning and a valid module; the corpus runs both ways [WASM-TARGET-DIRECT-VERIFY].
- [ ] The built-in engine for `--run` [WASM-TARGET-DIRECT-RUN]. Decide the engine by measured binary size and start-up time. Check: `osprey file.osp` runs on a machine with no clang, and the deep-recursion fixture of [WASM-TARGET-NODE] passes.
- [ ] The release build compiles the runtime to WebAssembly once per memory backend and ships it and `wasm-opt` with the compiler [WASM-TARGET-DIRECT-RUNTIME]; nothing compiled is committed ([REPO-NO-ARTIFACTS]).
  - [ ] Ship both modules and `wasm-opt` in the release archives.
- [ ] After any change to the shared codegen, run the corpus on every target before it merges: native GC, ARC and ownership, `wasm32`, and `wasm32-direct`.
- [ ] Browser build of the compiler. Check: the playground compiles and runs in the page; then delete the hosted compiler (`src/toolchain/webcompiler/`), its deploy workflow and its spend.

## Unsafe mode and output hooks [TARGET-HOOK-PLAN]

**Status: not started, and not the current focus.** The contract is [TARGET-UNSAFE] and [TARGET-HOOK]. The unit, boundary and origin steps above are the only work done for hooks now.

- [ ] Fix the spelling of a hook site and of `unsafe` in each flavor, with the other shapes of [the metaprogramming plan](../language/compile-time-metaprogramming.md#surface-syntax) [TARGET-HOOK-SITE].
- [ ] `--unsafe`, the safe-build warning and the unsafe-build notice [TARGET-UNSAFE]. Check: `--unsafe --sandbox` is refused; no environment variable, manifest key or profile turns the mode on.
- [ ] Apply hooks in the LLVM emitter, then in the wasm emitter, with the emitter's verifier run on each [TARGET-HOOK-CHECK].
- [ ] Evidence, cache keys and proof coverage report every applied hook; a hooked function is never reported as verified [TARGET-HOOK-RECORD].
- [ ] The differential test and the attack suite of [TARGET-VERIFY].

## Corpus: `osprey hunt` cannot explore (`HUNT_UNPORTABLE.txt`) [SYMEX-CORPUS]

`scripts/hunt` hunts these rows and marks each with its listed reason ([symbolic execution](../../specs/tooling/SymbolicExecution.md)).

- [ ] Model resumable continuations for KLEE: `__osprey_coro_new` is native code outside the explored module, so every path through a resumable handler ends `unmodelled`. Check: the 42 `fibers and continuations` rows finish a hunt with no `unmodelled` finding and are deleted.
- [ ] Give nested fibers room under the engine: a fiber runs on the stack of whatever waited for it, so `fiber_showcase` reaches KLEE's stack limit (`Maximum stack size reached`). Check: both twins finish a hunt and their two rows are deleted.
- [ ] Model sockets in the mock C library so programs explore past `http_create_server`, `http_create_client`, `websocket_create_server` and `osprey_net_local_address`. Check: the 19 `HTTP needs sockets`, `websocket_create_server` and `osprey_net_local_address` rows are deleted.
- [ ] Add a `pipe` model, then what process spawning needs after it. Check: the four `process spawning needs pipe` rows explore their spawn paths and are deleted.
- [ ] Decide per library whether to model or keep skipping: `PQlibVersion`, `osp_gfx_open`, `ios_host_log`, `osprey_ffi_cell`, `osprey_python_call`, `term_raw_mode`. Check: each of the ten rows is either modelled and deleted, or states why it stays.

## Mobile C ABI targets reject (`MOBILE_UNPORTABLE.txt`) [IOS-TARGET-CAPABILITIES] [IOS-HOST-ABI]

- [ ] Support resumable continuations on the mobile targets, where a suspended continuation cannot cross or outlive a synchronous host call (shared with [the effects plan](../safety/algebraic-effects-and-structured-concurrency.md)). Check: the 37 `a continuation for` rows match the native goldens on `ios-sim`, `macos`, `android-arm64` and `android-x64` and are deleted.
- [ ] Give the HTTP builtins a mobile implementation through the host (shared with [plan 0037](https://github.com/Nimblesite/osprey-native/blob/main/docs/plans/0037-osprey-native.md)). Check: the 14 `HTTP builtin` rows match the native goldens on all four targets and are deleted.
- [ ] Give the WebSocket builtins the same treatment. Check: the two `WebSocket builtin` rows match the native goldens and are deleted.
- [ ] Decide per target whether process spawning exists (no iOS implementation today, and the one manifest cannot express a per-target answer). Check: the four `process spawning builtin` rows are implemented and deleted, or the manifest is split and each target's rows are justified.
- [ ] Make `// @link: sqlite3` and `// @link: ssl` work in a mobile archive. Check: the four `link directive` rows match the native goldens and are deleted.

## wasm32 rejects (`WASM_UNPORTABLE.txt`) [WASM-TARGET-CAPABILITIES]

Tracking issue: #30.

- [ ] Remove the one-shot capability entries from the wasm32 corpus manifest when [the effects plan](../safety/algebraic-effects-and-structured-concurrency.md#targets-traces-and-editor) lands one-shot continuations. Check against the native goldens.
- [ ] Give wasm32 the HTTP builtins, which need sockets today. Check: the 14 `HTTP builtin` rows match the native goldens and are deleted.
- [ ] Give wasm32 the `listDir` directory builtin. Check: the two `directory access builtin` rows are deleted.
- [ ] Resolve the foreign C imports `sqlite3_open`, `fiber_set_deterministic_mode`, `osprey_net_local_address` and `websocket_stop_server` on wasm32, keeping the two documented browser host imports. Check: each is compiled to wasm or supplied by the host and its seven rows are deleted.
- [ ] When a manifest has no rows left, delete it with its branch in `src/toolchain/crates/run_test_corpus.sh` or `scripts/hunt` and its references in specs, scripts and `.github/workflows/ci.yml`. The four child-process rows are permanent on `wasm32-wasip1` ([target contract](../../specs/compiler/0022-WebAssemblyTarget.md#target-capability-checking-wasm-target-capabilities)).

## List loops [BUILTIN-LIST-APPEND]

Root: [#619](https://github.com/Nimblesite/osprey/issues/619). The specs are [BUILTIN-LIST-APPEND] and [BUILTIN-LIST-GET](../../specs/runtime/0012-Built-InFunctions.md).

- [x] [#517](https://github.com/Nimblesite/osprey/issues/517), [#616](https://github.com/Nimblesite/osprey/issues/616): a loop that alone holds its accumulator extends it in place under GC, ARC and ownership (`62d1ebc25`, which compiles only together with `328321062`).
- [x] [#617](https://github.com/Nimblesite/osprey/issues/617): a loop keeps a cursor on the list chunk it is reading (`328321062`); one tree walk for every read (`ab475ea3e`).
- [ ] [#617](https://github.com/Nimblesite/osprey/issues/617) follow-up: the Lean model of `osprey_list_read_chunk` returns one run that starts at index 0, so no proof sees a non-zero start. Model the 32-slot runs the C returns, so a proof fails if the compiler forgets to subtract the start.
- [x] The instruction gate builds and measures `pixelcompare` under GC and ARC (`bbd183f85`).
- [x] Record the two `pixelcompare` ratios, as CI measured them on x86-64 Linux: 6.306 under ARC and 6.788 under GC.
- [ ] [#645](https://github.com/Nimblesite/osprey/issues/645): bring both ratios down. GCC turns `-ftrapv` into a helper call for every signed add, two for each in-place append; clang checks inline.
- [ ] Run the GC, ARC and wasm corpora on these commits. Not run yet.
- [ ] A recursive step that binds `listGet(out, i)` before it appends to `out`, and a `match` on such a read, still copy under every backend. Pinned by `a_recursive_step_that_reads_first_is_copied` and `a_list_its_match_reads_is_copied`.
- [x] Model the in-place append as a runtime entry, with a theorem that a second owner faults (`71a581e3c`).
- [ ] Prove the in-place append helper's IR with the proof kernel, and raise the floor ([PROOF-COVERAGE-RATCHET]).
- [ ] [#516](https://github.com/Nimblesite/osprey/issues/516): the collector's `gc_lookup` and per-allocation thread checks.
- [ ] [#618](https://github.com/Nimblesite/osprey/issues/618): a packed byte list.
- [x] [#620](https://github.com/Nimblesite/osprey/issues/620): a bare `mut List()` filled in a handler arm passes `--check` but does not compile. The checker treated a `mut` as generic, which was also a memory-safety hole ([#621](https://github.com/Nimblesite/osprey/issues/621), [TYPE-BINDING-MUT]).

## JavaScript and .NET targets

Not accepted yet: feasibility work only. Both need a new emitter and a non-C runtime; Osprey owns the control-flow transform and treats host async features as scheduling primitives, never as the meaning of effects.

- [ ] Decide: Node only, or browsers too.
- [ ] Decide: .NET emits an IL assembly, C# source, or C# first and IL later.
- [ ] Decide: JavaScript `int` is `BigInt` or `number`.
- [ ] Decide: whether `resume` and blocking fibers are out of the MVP.
- [ ] Each is a new emitter on the [target model](#target-model-and-emitters-target-plan); the backend split is tracked there, not here.
- [ ] JavaScript MVP: ES modules and a runtime for values, ADTs, closures, `Result`, lists, maps and effect context. Check: the portable corpus matches its goldens.
- [ ] .NET MVP: the same surface with `Task`-backed fibers and channels. Check: the portable corpus matches its goldens.
- [ ] Shared resumable lowering: mark functions that cross suspension points (`perform`, `resume`, `yield`, `await`, `send`, `recv`, `select`) and lower them to compiler-emitted state machines or CPS. Check that control-operation programs give the native answers on both targets.

Background: [OCaml effects](https://ocaml.org/manual/5.5/effects.html), [Koka](https://koka-lang.github.io/koka/doc/index.html), [JS execution model](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Execution_model), [Node AsyncLocalStorage](https://nodejs.org/api/async_context.html#class-asynclocalstorage), [TC39 Async Context](https://github.com/tc39/proposal-async-context), [.NET AsyncLocal](https://learn.microsoft.com/en-us/dotnet/api/system.threading.asynclocal-1?view=net-10.0), [.NET Channels](https://learn.microsoft.com/en-us/dotnet/core/extensions/channels), [ECMA-335](https://ecma-international.org/publications-and-standards/standards/ecma-335/).

## Embedded targets [TARGET-EMBEDDED-PLAN]

Code for these targets is profiled on the device and optimised continuously, beside every item ([DEVICE-PERF]). The first consumer is the [Prism device](https://github.com/Nimblesite/perception/blob/main/docs/specs/device/device.md#perception-device-device).

Cross-compiled ARM Linux executables [TARGET-EMBEDDED-LINUX]:

- [ ] Failing CLI tests first: `--target=linux-arm64 --sysroot <dir> --compile` from macOS and Linux x86-64 produces an `aarch64` ELF executable; a missing or unusable sysroot is a typed error naming it [TARGET-EMBEDDED-LINUX-CROSS].
- [ ] Build the hardened C runtime for `aarch64-unknown-linux-gnu` against the sysroot, cached by the hash of sources, flags and sysroot [TARGET-EMBEDDED-LINUX-RUNTIME].
- [ ] Link with LLD against the sysroot; no host library may leak into the link.
- [ ] Run the test corpus under ARC on a GitHub-hosted ARM Linux runner in the CI test phase, byte-for-byte against the goldens, with coverage, and run a macOS cross-built executable on the same ARM runner [TARGET-EMBEDDED-LINUX-VERIFY].
- [ ] GPU kernels on this target are a compile error naming the feature, with a `failscompilation/` program [TARGET-EMBEDDED-LINUX-CAPS].

Real-time code [TARGET-EMBEDDED-REALTIME]:

- [ ] Decide and specify the source spelling for a real-time function in the language specification, with a regression and a `failscompilation/` program, before any code.
- [ ] Lower real-time functions with Clang's `nonblocking` effect; mark the runtime functions they may call.
- [ ] Compile error for a real-time call graph that reaches an allocation, free, blocking lock, fiber operation, I/O or such a handler, naming the call path.
- [ ] Real-time test build with `-fsanitize=realtime`; the synth render journeys run under it.
- [ ] Release of a value whose count reaches zero inside the callback is deferred to the end of the block, with a test that proves no free happens inside.

Bare metal [TARGET-EMBEDDED-BARE]: not started; it begins after the Prism device passes its hardware journeys on the embedded Linux target.

## Generated-code performance [MEM-BACKENDS-GC-HEAP]

The GC heap now allocates small blocks from size-class pages (`src/toolchain/compiler/runtime/memory_gc_pages.h`); what remains is the evidence.

- [ ] Record `rust-checked` timings with `make -C src/toolchain/benchmarks bench` (`run.sh` builds it with `-C overflow-checks=on`; `merge_results.py` and `report.py` render the column). Check: `src/toolchain/benchmarks/results/results.json` lists `rust-checked` in `languages` with a `status: "ok"` cell for every case, and `src/toolchain/website/src/_includes/benchmarks-tables.html` shows a `Rust (checked)` column.
- [ ] Re-time the page allocator with `make -C src/toolchain/benchmarks bench-osprey` on a quiet machine. Check: `binarytrees` under GC takes at most half its recorded 0.98 s, no Osprey GC cell is more than 5% slower than its record, and no other language's value changes.
- [ ] Mine the [Xu benchmarks](https://xulang.org/benchmarks/) for the Osprey bench. Find their cases and methods that `src/toolchain/benchmarks/cases` lacks, such as allocation-heavy, string, hash-map, closure and concurrency workloads, startup time, binary size and peak memory. Port the useful ones as new cases with an `expected.txt`, and adopt any measurement practice that makes the results more trustworthy. Check: each new case passes on `osprey-arc`, `osprey-gc`, `osprey-ownership` and `osprey-wasm` in a `bench-osprey` run. At least one new case allocates heavily enough to separate `osprey-ownership` from `osprey-arc`, which today match to within 3 ms on every case because both free through the same locked, tracked heap.

Out of scope: ARC allocation profiling, a moving or generational collector, and Windows support for GC.

## GPU computation and graphics backends

Moved to [the GPU and sized numerics plan](gpu-and-sized-numerics.md).
