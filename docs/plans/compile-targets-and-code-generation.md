# Compile targets and code generation

Contract: the [target model](../specs/compiler/Targets.md) ([TARGET]), [WASM-TARGET-CAPABILITIES], [IOS-TARGET-CAPABILITIES], [IOS-HOST-ABI], [SYMEX-CORPUS], [spec 0034 GPU computation](../specs/runtime/0034-GPUComputation.md), [spec 0037 arithmetic effects](../specs/language/0037-ArithmeticEffects.md), [performance gate](../specs/ecosystem/PerformanceGate.md), [GC heap layout](../specs/compiler/0018-MemoryManagement.md#tracing-heap-layout-mem-backends-gc-heap), [embedded targets](../specs/compiler/EmbeddedTargets.md) and the [graphics contract](../../src/osprey/examples/graphics/README.md).

Goal: every program in `src/osprey/tests/` and `src/osprey/examples/` runs on every target, the generated code meets the performance gate, and the GPU, embedded, JavaScript and .NET targets land behind one typed program. The three `src/osprey/tests/*_UNPORTABLE.txt` manifests are the corpus acceptance: a row leaves only when the program works on that target, and `src/toolchain/crates/run_test_corpus.sh` fails on any other change to them.

## Target model and emitters [TARGET-PLAN]

Contract: [Targets](../specs/compiler/Targets.md). This restructure comes first: every later target in this plan lands on it. Each step is test-first and changes no output byte ([TARGET-VERIFY]).

- [x] Declare the canonical AST in typeDiagram (`src/toolchain/schemas/ast.td`) and generate the types of `src/toolchain/crates/osprey-ast` from it, deleting the hand-written definitions; the hand-written visitors and helpers stay [TARGET-STAGES-MODELS]. Check: the AST JSON output and every compiler test are byte-identical; deslop reports no second definition of an AST type. Done: `make models` runs `scripts/make/rust-model.py` (Python-flavor Osprey) and `make _check_programs` fails when the committed `model.rs` differs from the generated one. The generated Rust is committed because the compiler that runs the generator is built from it.
- [ ] Remove the conventions `ast.td` needs because typeDiagram cannot say these things, by adding them to typeDiagram: documentation comments on types, fields and variants (today `#` comments, which its parser discards); fixed-width integers (`u32`); tuples; boxed fields; derives, the default variant and field visibility for Rust (today `#:` lines); and `alias` and `function` as field names (today written `alias_`, `function_`). Until then `typediagram --to rust` cannot produce this model and the generator reads the file line by line. Check: `typediagram --to rust src/toolchain/schemas/ast.td` equals `model.rs` and the script is deleted.
- [x] Declare `Target` in typeDiagram and generate its code. Replace the three `Target` enums (`ios.rs`, `android.rs`, `desktop.rs`), `parse_target` and the usage text in `osprey-cli/src/invocation.rs` and `host_archive_target` with the one table [TARGET-MODEL-TABLE]. Check: usage, parse errors and every diagnostic that names a target are produced from the table; deslop reports no duplicate; the CLI tests are unchanged and green. Done: `src/toolchain/schemas/target.td` generates `osprey-cli/src/target/model.rs` (`make models`); the rows are `target/table.rs`; `Cli.target` is the row. Variants nothing builds yet (external emitter, symbolic module, `lld`) are added with their first row.
- [x] Capabilities as data: `osprey-cli/src/target_capabilities.rs` reads the target's row and no longer matches on a name [TARGET-CAPS]. Check: the three `*_UNPORTABLE.txt` manifests and their diagnostics are unchanged. Done: every check asks `Target::has`.
  - [ ] Run the corpus on `wasm32`, `ios-sim` (or `macos`) and an Android target and confirm the three manifests and their diagnostics are unchanged.
- [x] One driver seam [TARGET-ADD]: the pipeline calls only the `Driver` trait of `osprey-cli/src/driver.rs` (options, text form, build, run), and `driver::of` selects the implementation from the row's emitter, artifact and SDK. A new target is a row, plus one `Driver` when no existing one builds it.
- [ ] Split the backend: typed program → lowered program, declared in typeDiagram, with structured control flow, closure conversion, ADT layout, the effect operation table, fiber and channel operations, resumable regions, memory operations, per-function calling convention and every runtime import made explicit [TARGET-LOWERED]. Check: LLVM output stays byte-identical across the corpus.
- [ ] Move the LLVM emitter behind the emitter contract: lowered program in, output units and the origin map out [TARGET-EMIT]. Check: debug information, coverage and profiles read the map and their tests are unchanged.
- [ ] Units and boundaries: every function and every hookable expression is emitted as a unit, and the LLVM emitter publishes its boundary representation [TARGET-EMIT-REGION], [TARGET-EMIT-BOUNDARY]. Check: a test replaces one unit's output with an equal hand-written unit through the internal seam and the program's bytes of output are unchanged. This is the allowance output hooks need; no hook syntax is built here.
- [ ] Proof coverage per emitter [PROOF-COVERAGE-EMITTER](../specs/tooling/ProofCoverage.md#emitters-and-targets-proof-coverage-emitter): `proof-coverage repo` reads the emitters from the target table, the coverage row gains the emitter field, `proof-coverage-sum` prints one `TOTAL EMITTED <emitter>` row each, and the completeness check compares the translator's rows with the emitter's map. Check: the `ir` figure and floor are unchanged to the hundredth; a test emitter with no floor scope fails; a unit missing from the rows fails.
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

Contract: [the direct emitter](../specs/compiler/0022-WebAssemblyTarget.md#direct-emitter-wasm-target-direct); the reasoning is in the [backend toolkit research](../research/backend-toolkits/README.md). The LLVM `wasm32` target stays as it is.

- [x] Failing CLI test first: `--target=wasm32-direct` builds and runs the hello fixture with no clang, `wasm-ld` or WASI sysroot on the machine. Done: three tests at the end of `osprey-cli/tests/cases/compile_run.rs` run `osprey` with a `PATH` holding only `wasmtime`; the tour matches its golden under ARC and ownership, `--compile` writes one module exporting only `memory` and `_start` with no `osprey_web` import, and `--memory=gc` and `--llvm` are refused by name.
- [x] The `wasm32-direct` row and its driver [TARGET-ADD]: `Emitter::Wasm` in `target.td`, one row in `target/table.rs` that differs from `wasm32` only in emitter, steps and runtime, and the `Direct` driver (`osprey-cli/src/wasm_direct.rs`). No other CLI code names the target. `src/toolchain/crates/osprey-cli/src/target/` was hidden by the `.gitignore` rule `target/` and never committed; it is un-ignored.
- [x] Spike the join of the program and the shipped runtime into one command module [WASM-TARGET-DIRECT-JOIN]: how the program's data, its function table entries and its entry point are placed, and how unreached runtime functions are dropped. Record the design and the size of the hello module here. Check: the module runs under wasmtime, Node's WASI host and the browser shim with no loader of its own, and has no `osprey_web` import. Done (`osprey-wasm/src/join.rs`): the runtime module (`wasm-ld --export-all --export-table`, built with clang at release time) is read with `wasmparser`; only the runtime functions reachable from what the program names, `_start`, `malloc` and the table are kept, renumbered by `Reencode`, then the program's functions, then a new `_start`. The program's data is one passive segment that `_start` copies into a `malloc`'d block and patches with the addresses it holds (`$data_base` global); address-taken functions get table slots after the runtime's; the runtime's `__main_void` calls through `__osprey_entry`, which `_start` points at the program's `main`. Exports are `memory` and `_start`. The hello tour is 91,950 bytes (the `wasm32` module is 60,146) and its output is byte-identical under wasmtime and Node's WASI host, with no `osprey_web` import. The browser shim run is still owed.
- [ ] The wasm emitter, written against [TARGET-EMIT] with `wasm-encoder`, using only the features of [WASM-TARGET-DIRECT-FEATURES] and validating every module before writing it [WASM-TARGET-DIRECT-VALID]. Check: the corpus matches the native goldens under ARC and ownership; the CI `wasm` job runs it; the differential test against `wasm32` passes; a test feeds the validator a broken unit and gets the compiler error, not a file. Progress: `src/toolchain/crates/osprey-wasm` reads the interim IR text [WASM-TARGET-DIRECT-INTERIM] and validates every module. Of the 136 corpus programs with goldens that `wasm32` accepts, 110 compile and 107 print the same bytes as `wasm32` under ARC; the other three differ only by random temp-file names or compiler notes `--run` prints. Status: the whole corpus through the CLI (`OSPREY_CORPUS_PART=programs OSPREY_TARGET=wasm32-direct zsh src/toolchain/crates/run_test_corpus.sh arc`) gave 227 of 279 goldens (floor 278) on a binary built before the overflow, `half` and `roundeven` fixes below.
  - [x] Validator test: `osprey-wasm/src/tests.rs` feeds a unit returning `i64` from an `i32` function and gets `the emitted WebAssembly is not valid: … type mismatch`, never a module; unknown types, missing functions and blocks, an unclosed body and an unreadable runtime module are each named.
  - [x] Every-width overflow and saturating intrinsics (`osprey-wasm/src/arith.rs`): `{s,u}{add,sub,mul}.with.overflow` and `{s,u}{add,sub}.sat` at 8, 16, 32 and 64 bits.
  - [x] `half`: binary16 is its bits in an `i32`, widened and narrowed through the runtime's `__extendhfsf2` and `__truncsfhf2`; `double` to `half` is refused rather than rounded twice.
  - [x] Every libc and libm function in the runtime module (so `powf` and the rest resolve); the join drops what a program does not reach.
  - [x] `llvm.roundeven` is wasm's `nearest` (`math_builtins`, `sized_floats` stopped on it).
  - [ ] Rerun the corpus on `wasm32-direct` under ARC with the current binary, then fix each program still failing. The 27 programs (both flavors of most) that failed on the older binary: `core/arithmetic/{boundary_error_stress,effect_policies,result_chain_unary_stress}`, `core/collections/{list_map_filter_sort,shared_field_list_recursion}`, `core/foundations/checks`, `core/gpu/{kernel_frontier,stress}`, `effects/staged/{reactive_signals,signal_snapshot_signature,std_signals}`, `modules/module_effect_records`, `regressions/basics/functional/forwarded_callbacks`, `regressions/basics/games/space_trader`, `regressions/basics/json/json_typed_values`, `regressions/basics/math/math_builtins`, `regressions/basics/types/{contextual_records,record_update_basic,recursive_generic_specialization,sized_floats,sized_integers,sized_integers_fibers}`, `regressions/effects/{multishot_many,static_discharge}`, `regressions/fiber/fiber_showcase`, `regressions/issues/{signal_refresh_call_argument,signal_refresh_field_on_call}`. Check: 278 or more goldens pass, the floor in `run_test_corpus.sh`.
  - [ ] The same corpus under `--memory=ownership`.
  - [ ] Add the `wasm32-direct` corpus run to the CI `wasm` job, with `make _runtime_wasm_direct` (it needs `llvm-nm` and `wasm-ld` on the runner).
  - [ ] The differential test that holds `wasm32` and `wasm32-direct` to the same bytes of output for every program both accept [WASM-TARGET-DIRECT-VERIFY]. The scratch run reached 107 of 110 identical, the three differing only by random temp-file names or compiler notes.
  - [ ] Run the joined module under the browser shim (the join item's last owed check).
  - [ ] Bring `osprey-wasm` under the code rules: `parse.rs` (725 lines) and `body.rs` (542) are over 500 lines, and many functions are over 20 lines.
  - [ ] Add an `osprey-wasm-direct` column to `src/toolchain/benchmarks/run.sh` so the speed parity recorded below is held by the benchmark run, not a scratch script.
  - [ ] Saturating arithmetic without `i128` in the shared codegen (`osprey-codegen/src/arithmetic.rs`): `llvm.{s,u}{add,sub}.sat` and an overflow-checked multiply clamped by sign, faster on every target. A first version was written and withdrawn unverified; owed: the change, then the corpus under GC, ARC, ownership, `wasm32` and `wasm32-direct`.
- [x] Efficient output, not only equal output [WASM-TARGET-DIRECT-FLOW] [WASM-TARGET-DIRECT-PASSES]: structured control flow from the dominator tree replaces the first cut's `br_table` dispatch loop, and inlining, constant folding, tail-recursion-to-loop, dead-function removal, slot promotion and shift division run before writing. Check: best-of-three wall time under wasmtime against the `wasm32` module (clang `-O2` plus `wasm-ld`), output identical in every case. Done: fib 0.10 s vs 0.08 s, tak 0.15 vs 0.15, collatz 0.07 vs 0.06, primes 0.05 vs 0.05, nestedloop 0.11 vs 0.10, ackermann 0.41 vs 0.33, binarytrees 0.58 vs 0.62, quicksort 0.05 vs 0.05, mergesort 0.06 vs 0.05, listops 0.03 vs 0.03; the dispatch-loop build was up to 6× slower (nestedloop 0.58 s). Modules are about 33 KB larger than `wasm32`'s because the runtime module keeps whole libc functions clang's link drops; shrinking it is part of [WASM-TARGET-DIRECT-RUNTIME].
- [ ] Shrink the joined module: the hello tour is 91,950 bytes against `wasm32`'s 60,146, because the runtime module's libc functions arrive whole. Check: within 10% of `wasm32` for the hello tour.
- [ ] Read the lowered program instead of the IR text [WASM-TARGET-DIRECT-INTERIM] once [TARGET-LOWERED] exists, deleting `parse.rs`, the control-flow reconstruction and whichever passes the lowered program makes redundant.
- [ ] `--wat`, the name section and the origin map [WASM-TARGET-DIRECT-TEXT] [WASM-TARGET-DIRECT-NAMES]. Check: `--llvm` on `wasm32-direct` and `--wat` on `wasm32` are errors; a trapping fixture's trace names the Osprey function.
- [ ] The WebAssembly translator to Lean in the IR-to-Lean package, the gates that prove emitted WebAssembly and the `wasm` floor [PROOF-COVERAGE-EMITTER-FLOOR]. Check: the emitter does not merge until its figure is at least the `ir` floor of that day [PROOF-COVERAGE-EMITTER-ENTRY]; `verify-threshold-ratchet.mjs` covers the new scope.
- [ ] `wasm-opt` by default, found at build time [WASM-TARGET-DIRECT-OPT]. Check: a test with it present and a test with it absent, the second asserting the exact warning and a valid module; the corpus runs both ways [WASM-TARGET-DIRECT-VERIFY].
- [ ] The built-in engine for `--run` [WASM-TARGET-DIRECT-RUN]. Decide the engine by measured binary size and start-up time. Check: `osprey file.osp` runs on a machine with no clang, and the deep-recursion fixture of [WASM-TARGET-NODE] passes.
- [ ] The release build compiles the runtime to WebAssembly once per memory backend and ships it and `wasm-opt` with the compiler [WASM-TARGET-DIRECT-RUNTIME]; nothing compiled is committed ([REPO-NO-ARTIFACTS]).
  - [x] `make _runtime_wasm_direct` links `osprey_runtime_wasm_{arc,ownership}.wasm` (the WASI archive, `wasm_direct_entry.c`, all of libc and libm, `--export-all --export-table`) into `src/toolchain/compiler/lib/`, gitignored; `_test_rust` depends on it.
  - [ ] Ship both modules and `wasm-opt` in the release archives.
- [ ] After any change to the shared codegen, run the corpus on every target before it merges: native GC, ARC and ownership, `wasm32`, and `wasm32-direct`.
- [ ] Browser build of the compiler. Check: the playground compiles and runs in the page; then delete the hosted compiler (`src/toolchain/webcompiler/`), its deploy workflow and its spend.

## Unsafe mode and output hooks [TARGET-HOOK-PLAN]

**Status: not started, and not the current focus.** The contract is [TARGET-UNSAFE] and [TARGET-HOOK]. The unit, boundary and origin steps above are the only work done for hooks now.

- [ ] Fix the spelling of a hook site and of `unsafe` in each flavor, with the other shapes of [the metaprogramming plan](compile-time-metaprogramming.md#surface-syntax) [TARGET-HOOK-SITE].
- [ ] `--unsafe`, the safe-build warning and the unsafe-build notice [TARGET-UNSAFE]. Check: `--unsafe --sandbox` is refused; no environment variable, manifest key or profile turns the mode on.
- [ ] Apply hooks in the LLVM emitter, then in the wasm emitter, with the emitter's verifier run on each [TARGET-HOOK-CHECK].
- [ ] Evidence, cache keys and proof coverage report every applied hook; a hooked function is never reported as verified [TARGET-HOOK-RECORD].
- [ ] The differential test and the attack suite of [TARGET-VERIFY].

## Corpus: `osprey hunt` cannot explore (`HUNT_UNPORTABLE.txt`) [SYMEX-CORPUS]

`scripts/hunt` hunts these rows and marks each with its listed reason ([symbolic execution](../specs/tooling/SymbolicExecution.md)).

- [ ] Model resumable continuations for KLEE: `__osprey_coro_new` is native code outside the explored module, so every path through a resumable handler ends `unmodelled`. Check: the 42 `fibers and continuations` rows finish a hunt with no `unmodelled` finding and are deleted.
- [ ] Give nested fibers room under the engine: a fiber runs on the stack of whatever waited for it, so `fiber_showcase` reaches KLEE's stack limit (`Maximum stack size reached`). Check: both twins finish a hunt and their two rows are deleted.
- [ ] Model sockets in the mock C library so programs explore past `http_create_server`, `http_create_client`, `websocket_create_server` and `osprey_net_local_address`. Check: the 19 `HTTP needs sockets`, `websocket_create_server` and `osprey_net_local_address` rows are deleted.
- [ ] Add a `pipe` model, then what process spawning needs after it. Check: the four `process spawning needs pipe` rows explore their spawn paths and are deleted.
- [ ] Decide per library whether to model or keep skipping: `PQlibVersion`, `osp_gfx_open`, `ios_host_log`, `osprey_ffi_cell`, `osprey_python_call`, `term_raw_mode`. Check: each of the ten rows is either modelled and deleted, or states why it stays.

## Mobile C ABI targets reject (`MOBILE_UNPORTABLE.txt`) [IOS-TARGET-CAPABILITIES] [IOS-HOST-ABI]

- [ ] Support resumable continuations on the mobile targets, where a suspended continuation cannot cross or outlive a synchronous host call (shared with [the effects plan](algebraic-effects-and-structured-concurrency.md)). Check: the 37 `a continuation for` rows match the native goldens on `ios-sim`, `macos`, `android-arm64` and `android-x64` and are deleted.
- [ ] Give the HTTP builtins a mobile implementation through the host (shared with [plan 0037](https://github.com/Nimblesite/osprey-native/blob/main/docs/plans/0037-osprey-native.md)). Check: the 14 `HTTP builtin` rows match the native goldens on all four targets and are deleted.
- [ ] Give the WebSocket builtins the same treatment. Check: the two `WebSocket builtin` rows match the native goldens and are deleted.
- [ ] Decide per target whether process spawning exists (no iOS implementation today, and the one manifest cannot express a per-target answer). Check: the four `process spawning builtin` rows are implemented and deleted, or the manifest is split and each target's rows are justified.
- [ ] Make `// @link: sqlite3` and `// @link: ssl` work in a mobile archive. Check: the four `link directive` rows match the native goldens and are deleted.

## wasm32 rejects (`WASM_UNPORTABLE.txt`) [WASM-TARGET-CAPABILITIES]

Tracking issue: #30.

- [ ] Implement one-shot continuations on wasm32 when the stack-switching proposal lands ([the effects plan](algebraic-effects-and-structured-concurrency.md)). Check: the 37 `a continuation for` rows match the native goldens and are deleted; a `many` program never appears in the manifest ([EFFECTS-INV-MULTISHOT-WASM], [CI-MULTISHOT-WASM]).
- [ ] Give wasm32 the HTTP builtins, which need sockets today. Check: the 14 `HTTP builtin` rows match the native goldens and are deleted.
- [ ] Give wasm32 the `listDir` directory builtin. Check: the two `directory access builtin` rows are deleted.
- [ ] Resolve the foreign C imports `sqlite3_open`, `fiber_set_deterministic_mode`, `osprey_net_local_address` and `websocket_stop_server` on wasm32, keeping the two documented browser host imports. Check: each is compiled to wasm or supplied by the host and its seven rows are deleted.
- [ ] When a manifest has no rows left, delete it with its branch in `src/toolchain/crates/run_test_corpus.sh` or `scripts/hunt` and its references in specs, scripts and `.github/workflows/ci.yml`. The four child-process rows are permanent on `wasm32-wasip1` ([target contract](../specs/compiler/0022-WebAssemblyTarget.md#target-capability-checking-wasm-target-capabilities)).

## JavaScript and .NET targets

Not accepted yet: feasibility work only. Both need a new emitter and a non-C runtime; Osprey owns the control-flow transform and treats host async features as scheduling primitives, never as the meaning of effects.

- [ ] Decide: Node only, or browsers too.
- [ ] Decide: .NET emits an IL assembly, C# source, or C# first and IL later.
- [ ] Decide: JavaScript `int` is `BigInt` or `number`.
- [ ] Decide: whether `resume` and blocking fibers are out of the MVP.
- [ ] Each is a new emitter on the [target model](#target-model-and-emitters-target-plan); the backend split is tracked there, not here.
- [ ] JavaScript MVP: ES modules and a runtime for values, ADTs, closures, `Result`, lists, maps and effect context. Check: the portable corpus matches its goldens.
- [ ] .NET MVP: the same surface with `Task`-backed fibers and channels. Check: the portable corpus matches its goldens.
- [ ] Shared resumable lowering: mark the functions that cross suspension points (`perform`, `resume`, `yield`, `await`, `send`, `recv`, `select`) and lower them to compiler-emitted state machines or CPS; mapping `resume` onto promises, `Task` or plain calls is the one too-lossy approach. Check: control-operation programs give the native answers on both targets, and `many` continuations run as the ordinary heap closures the compiler already writes ([EFFECTS-INV-MULTISHOT-PORTABLE], [the effects plan](algebraic-effects-and-structured-concurrency.md)).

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

Contract: [spec 0034](../specs/runtime/0034-GPUComputation.md). `gpuScan` and `gpuFilter` have device forms; GPT-2 runs every kernel and product on the selected device; Half A is done and the 2× native-reference gate (Half B) is not.

Device coverage gates:

- [ ] Preserve recovering `Arith` policies in selected-device regions [ARITH-DEVICE-RECOVERY]: under a wrapping handler forced Metal returns a handled `Error` instead of an abort, but the host recovers and the device does not, so `mlkernels` and `Qwen3_5Device.wrapping` fail on Metal. Check: the no-trap contract and the fault tests in `src/toolchain/compiler/runtime/gpu_device_tests.c` hold on the device.
- [ ] Transcendental determinism [FLOAT-IEEE-RESULTS]: one shared host/device `exp`/`ln`/`tanh` (`gpu32_exp`/`gpu32_tanh` in `gpu_device_lib.metal` already agree bit for bit with the host), verified exact across vendors before it is claimed; `gpu_shader_tests.c` proves there is no universal correct rounding.
- [ ] Kernel-to-kernel fusion and capability negotiation beyond the two adapters ([GPU-BACKEND-HOST], [GPU-BACKEND-PORTABILITY]; the [LLM-SPEED] lever, with [the local coding model plan](local-coding-model-and-agent.md)): the package model's token still spends about 2,000 small generated kernels per pass. Check: an `OSPREY_GPU_TIMING=2` profile shows fewer dispatches and less device time per token than the recorded 2,230-dispatch profile, with the numbers under `src/toolchain/benchmarks/`.
- [ ] Device-index arithmetic without workarounds: let a kernel take a run-time non-zero divisor without a fault word (`may_fault` in `gpu_runtime.c`), prove host and device agree, then delete `Div`, `quot` and `rem` from `src/osprey/examples/llms/qwen/model/src/device.py`.
- [ ] Make the selected device visible: `OSPREY_GPU` unset means the host oracle, so `osprey test` should name the adapter in its summary, with a test for host and Metal.
- [ ] Add a required forced-Metal lane for `src/osprey/packages/transformers/tests` beside the core GPU corpus in `.github/workflows/ci.yml`.
- [ ] Host and Metal differential over the real Qwen workload: compare the stages' bytes between the two, or record the tolerance per stage with its reason [FLOAT-IEEE-RESULTS].
- [ ] Vendor-neutral substrate checkpoint [GPU-BACKEND-PORTABILITY]: record the shared device representation and launch/transfer interface for Metal, SPIR-V and WebGPU (optional CUDA never determines the common ABI or requires CUDA tooling), with benchmark evidence.
- [ ] CI with and without GPUs: adapter code compiles on its platforms, and hardware lanes verify completed device dispatch and host parity on Apple, AMD, Intel and NVIDIA; a CUDA-only lane cannot close portable GPU delivery.
- [ ] Benchmark gate: within 2× of a native reference on the same GPU at matching precision for the stencil and reduction micro-benchmarks and for GPT-2 Half B before the device flag is promoted; record the numbers under `src/toolchain/benchmarks/`.
- [ ] GPT-2 Half B: unchanged `src/osprey/examples/llms/gpt2/` source against a native reference on the same GPU at matching precision within 2×, with CUDA as the NVIDIA comparison only; record completed device commands and prove execution without CUDA on a non-NVIDIA GPU.

Effect-selected execution:

- [ ] Lexical adapter selection [GPU-DEVICE]: a handler-scoped selector replaces the `OSPREY_GPU` environment bootstrap; unknown selections keep failing in `src/toolchain/compiler/runtime/gpu_selection_tests.c::invalid_case`.
- [ ] Platform kernel sets as static handlers ([LLM-KERNELS-STATIC], [the local coding model plan](local-coding-model-and-agent.md)): one effect over the products and attention with reference, mac (MLX through mlx-c) and cuda (cuBLASLt and cuDNN on Windows) handlers chosen at compile time, plus a CI job that compiles the cuda build on a hosted Windows runner without a GPU.
- [ ] Design review against Xie et al. (ICFP 2024) on handler commutation before any device interpretation reorders operations.

Backend coverage and graphics convergence:

- [ ] Multi-dimensional index spaces (rank-2/rank-3) shared by the device adapters: a `build2`/`get2` pair with declared shapes in the `Tensor<B>` effect, designed against the attention and LayerNorm in `src/osprey/examples/llms/gpt2/model/model.osp` ([GPU-BUFFER] rank-1 limit; [GPU-MATMUL] shape arguments).
- [ ] SPIR-V compute coverage for AMD, Intel and NVIDIA without CUDA: unchanged-source GPT-2 and the differential device gates [GPU-BACKEND-PORTABILITY].
- [ ] WebGPU/WGSL backend paired with wasm32 [GPU-BACKEND-PORTABILITY]; WGSL and SPIR-V are one device sublanguage with two spellings.
- [ ] Optional CUDA interop through the shared backend contract; test that removing CUDA leaves non-CUDA GPU execution available.
- [ ] Extend the differential harness (`src/toolchain/crates/run_test_corpus.sh`) so every backend must match the host goldens byte-for-byte.
- [ ] Metal kernel and graphics coverage in macOS CI: compute kernels already reach Metal through `src/toolchain/crates/osprey-codegen/src/gpu_device.rs`; graphics convergence reuses that path and the uniform ABI `src/osprey/examples/graphics/ospgfx_abi.h`.
- [ ] Graphics convergence: a device shader emitter over the extracted-kernel ABI [GPU-KERNEL-EXTRACT], MSL first, with `ospgfx_abi.h`'s slot protocol as the uniform binding. Check: one scene's fragment body written as an Osprey kernel renders a frame byte-identical to the hand-written shader at matched uniforms, and `base.metal` becomes generated output with the hand-written library kept as the differential reference.
- [ ] When convergence lands, add `[GFX-HOST-PORTABLE]` to [GraphicsBackends](../specs/runtime/GraphicsBackends.md) and reference `[GFX-ABI]`, `[GFX-SHADER-LIB]` and `[GFX-UNIFORMS]` from the implementing code.

Graphics plumbing (the WinUI scene window, for [plan 0037](https://github.com/Nimblesite/osprey-native/blob/main/docs/plans/0037-osprey-native.md)):

- [ ] Draw the three scenes on a hardware Direct3D 12 adapter and compare a frame with the Mac's at matched uniforms, the only proof of the cbuffer packing and matrix order.
- [ ] WinUI window: `OspreyHost.exe --scene <scene.dll>` with a `SwapChainPanel`, the `ospgfx_host_bind` callbacks (attach, state, title), a composition swap chain (`CreateSwapChainForComposition`), the scene loop on its own thread and the WARP fallback; `make -C src/toolchain/targets/macos graphics SCENE=kali` on Windows builds the scene DLL, bridge and host.
- [ ] Extend `src/toolchain/crates/osprey-cli/tests/graphics_scenes/frame.rs`: stub `CreateSwapChainForComposition` and the host callbacks; injected-failure cases for a failed attach, a closed window and a resize.
- [ ] Thread test: the ARC runtime on Windows must not assume a particular thread.
- [ ] Graphics smoke: `OSPREY_GFX_FRAMES=120 make -C src/toolchain/targets/macos/tests graphics` renders each scene and fails on a single-colour frame.
- [ ] Delete the Win32 window path (`src/osprey/examples/graphics/ospgfx_d3d12_window.c` and the message pump) once the WinUI window renders; update `src/osprey/examples/graphics/README.md`.
- [ ] Add the graphics job to `.github/workflows/winui.yml`: fxc every entry, the bridge with `-Wall -Werror`, a drift guard and a 120-frame WARP smoke of all three scenes.

Autodiff and schedules:

- [ ] Autodiff design spike: Enzyme-style AD over the emitted IR against a source-level categorical core (Elliott, ICFP 2018) with Dex's parallelism-preserving accumulation and Slang.D's differentiable-type safety; a design doc before any surface.
- [ ] Optional typed schedule layer (Halide/Exo separation), algorithm untouched; CuTe/ThunderKittens tile semantics as the expressiveness bar.
- [ ] Publish the device sublanguage's type-and-effect rules (PLDI/ICFP/ARRAY) once the stages above are implemented.

MLIR investigation (decides only, and builds nothing; MLIR may be a backend but never changes source semantics [STAGE-DIALECT-INDEPENDENT], and the goal is the simplest design that keeps the hand-rolled path's fine-grained control):

- [ ] Map every device construct to an upstream dialect and record each gap: `gpuMap`/`gpuZipWith` → `linalg.generic`, `gpuFold` → `linalg.reduce`, `gpuScan`/`gpuFilter` → `scf` + `gpu` (or say why not), `gpuMatMul`/`gpuMatMulQuant` → `linalg.matmul` plus a Q4_K dequantize op, and buffers → `memref`/`tensor` with [GPU-BUFFER-RESIDENT] residency.
- [ ] Checked arithmetic: design `osprey.checked_*` ops whose conversion lowers to overflow-flagged `arith` plus the `Arith` handler's recovery path, so [ARITH-TOTAL] holds on every device (the one construct with no upstream equivalent).
- [ ] Prototype: lower one admitted kernel (the GPT-2 GELU map) and one product through `linalg → scf.parallel → gpu → nvvm/spirv`, and diff the output against the host goldens and the current Metal path.
- [ ] Measure dispatch count and device time per GPT-2 and Qwen token against the 2,230-dispatch baseline; `linalg` fusion and tiling are the main reason to switch, so the prototype must show them.
- [ ] Speed gate, head to head: benchmark both lowerings of every admitted kernel shape in `src/osprey/tests/core/gpu`, `gpuMatMul`/`gpuMatMulQuant` at the GPT-2 and Qwen shapes, and a whole GPT-2 and Qwen token on the same GPU at matched precision, with repeated runs and variance committed under `src/toolchain/benchmarks/`. A construct moves to MLIR only when MLIR matches or beats the hand-rolled path; a kept hand-rolled lowering cites its measurement.
- [ ] Cost: build and ship size of the MLIR C++ libraries, Rust access through [`melior`](https://github.com/raviqqe/melior) or the C API, the Windows (MSVC) and wasm32 toolchains, and CI time; the release (Shipwright, Homebrew, Scoop) must not need a user-installed LLVM/MLIR.
- [ ] Metal, which MLIR has no target for: decide between SPIR-V → MSL (SPIRV-Cross) and keeping the Metal emitter, and measure the cost against today's native path on Apple GPUs.
- [ ] Where MLIR enters the pipeline: (a) a GPU-only backend fed from the typed AST at the kernel-extraction seam [GPU-KERNEL-EXTRACT], (b) an Osprey dialect for the whole program with effects, handlers and static discharge as conversion passes [EFFECTS-STATIC-DISCHARGE], or (c) MLIR types and ops carried in the AST. Test (a) first; (c) couples the language core to a C++ framework.
- [ ] Replace or allow both: pick the simplest of (1) MLIR lowers everything and custom kernels are dialect ops with their own lowering, or (2) layered, where MLIR lowers the standard constructs and a narrow escape hatch keeps the hand-rolled emitter for what it cannot express or tune well. Every construct keeps exactly one lowering; a selectable parallel path is ruled out as duplication.
- [ ] Escape-hatch criteria, if layered: name the constructs that keep the hand-rolled emitter and the measured reason for each; prove that a new custom kernel needs no change to the MLIR path and that removing the escape hatch would lose something real.
- [ ] Decision record: the chosen shape, the measurements behind it and the files deleted; a construct MLIR wins loses its hand-rolled lowering in the same change.

Settled constraints: no signed 64-bit division on a device (divide unsigned magnitudes only), and never a Metal device across `fork`; a kernel's captures decide its device form, and a device run's recorded reason explains an abort; a new combinator sits on the existing chassis (`kernel_of`, `map_into`, `reduction`, `kernel_loop`) with `gpu::is_scalar` as the element rule, and new lowering goes in a new module beside `src/toolchain/crates/osprey-codegen/src/gpu/buffer.rs`, cache-keyed through `test_cache_key` in `src/toolchain/crates/osprey-cli/src/executable_cache.rs`; `GOLDEN_MIN` and `GPU_MODE_MIN` in `run_test_corpus.sh` are never lowered; twins emit identical IR and goldens are byte-exact under GC, ARC and wasm32; `base/base.osp` and every `scene.osp` stay byte-identical across backends, `ospgfx_abi.h`'s static-inline helpers are included with `-I` and never pasted, and the bridge stays `-Wall -Werror`.
