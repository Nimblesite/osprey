# GPU computation, graphics backends and sized numerics

**Open issues:** [#346](https://github.com/Nimblesite/osprey/issues/346) GPU and staged-effects spec and coverage gaps · [#368](https://github.com/Nimblesite/osprey/issues/368) Windows GC: garbage GPU buffer length

Contract: [spec 0034 GPU computation](../../specs/runtime/0034-GPUComputation.md), [graphics backends](../../specs/runtime/GraphicsBackends.md) and the numeric contract in [the type system](../../specs/language/0004-TypeSystem.md). The other targets are in [the compile targets plan](compile-targets-and-code-generation.md).

## CUDA first [GPU-BACKEND-CUDA]

**User priority, critical: [workstream 0a](../README.md#0a-cuda).** 🚧 Nothing here exists yet. CUDA becomes the third adapter behind the contract Metal and OpenCL already share ([GPU-BACKEND-PORTABILITY](../../specs/runtime/0034-GPUComputation.md#vendor-independence--gpu-backend-portability)), so the same Osprey source runs on it unchanged. Take the steps in order.

- [ ] **Spec.** Add `[GPU-BACKEND-CUDA]` to spec 0034: what the adapter loads, how kernels are compiled, which arithmetic settings are fixed, and what the user must install. Correct its sentence that no CUDA code is involved when the adapter lands.
- [ ] **Decide how kernels become PTX**, with one `float32` map built both ways and the result recorded in the spec:
  - NVIDIA's runtime compiler, [NVRTC](https://docs.nvidia.com/cuda/nvrtc/index.html), fed the C-family source that Metal and OpenCL share. It ships with the CUDA Toolkit, not the driver, so find out whether Osprey may ship it or the user must install it.
  - LLVM's [NVPTX target](https://llvm.org/docs/NVPTXUsage.html), which needs a second lowering of each kernel.
- [ ] **Adapter.** `gpu_cuda.c` and `gpu_cuda_api.h` beside `gpu_opencl.c`, loading NVIDIA's driver library at run time, so building or running Osprey without CUDA needs nothing from NVIDIA. It covers device, context, module, kernel, buffers, launch, readback and release. Check: a mock-driver suite like `gpu_opencl_tests.c` fails each driver call in turn, and every failure is an `Error` that names the call, with nothing leaked and no retry on the host.
- [ ] **Selection** ([GPU-DEVICE](../../specs/runtime/0034-GPUComputation.md#device-selection--gpu-device)). `OSPREY_GPU=cuda` selects it, `gpuDevice()` answers `cuda:0`, and `auto` takes CUDA on a machine with an NVIDIA card, then OpenCL. Check: `gpu_selection_tests.c` covers CUDA present, absent and failing to start, and Metal and OpenCL still run with CUDA removed.
- [ ] **Arithmetic** ([GPU-DEVICE-NATIVE](../../specs/runtime/0034-GPUComputation.md#native-arithmetic--gpu-device-native)). Results match the host's bytes wherever the spec promises it. NVRTC merges a multiply and an add by default, which changes results, so it is turned off (`--fmad=false`); division, square root and denormals keep their exact settings. Check: the mock suite reads the options passed, and turning merging back on makes a hardware test fail.
- [ ] **Kernels on an NVIDIA card.** All of `src/osprey/tests/core/gpu` passes with CUDA forced, in both flavors under GC and ARC, with the launches counted to show that the card did the work. Needs the Windows machine; Linux needs a card we do not have yet.
- [ ] **LLMs: run.** GPT-2 from the published weights gives the same 20 tokens on CUDA as the recorded Metal run, from unchanged source. Needs the card.
- [ ] **LLMs: train.** The GPT-2 training run that works on Metal runs on CUDA, with its time recorded beside llm.c's on the same card. Needs the card.
- [ ] **Speed.** Within 2× of a native CUDA program on the same card for the stencil, the reduction and the matrix product, recorded under `src/toolchain/benchmarks/`. The fast products for the local coding model (cuBLASLt and cuDNN) stay in [Osprey AI's plan](https://github.com/Nimblesite/osprey-ai/blob/main/docs/plans/local-coding-model.md).
- [ ] **CI.** The adapter and its mock suite build and run on Linux and Windows on every pull request, with no card. Runs on the card are made by hand and recorded with date, card and driver: a rented GPU machine is used only if it scales to zero.
- [ ] **Ship and say so.** The release carries the adapter. Only then do the homepage, the docs and the [messaging brief](../../messaging/osprey.md) drop "not released yet".

## Sized numeric types and native device arithmetic

Eight sized types exist beside `int` and `float` as ordinary primitives, `GpuBuffer<T>` stores `T` at its own width, and a `float32` kernel runs native binary32 on the device, bit for bit the host's result for `+ - * /`, `sqrt` and the comparisons; nothing widens silently and the emulation builtins are gone. The types, host arithmetic, dense buffers, device dialect, loaders and FFI are landed. What remains is the GPU failure-path migration under [FAILURE-EXPLICIT], the forced-Metal gate on the ML workloads, and the final verification.

Specs: [0004 Type System](../../specs/language/0004-TypeSystem.md) (`TYPE-NUMERIC-*`, with the type table and the literal, overflow and conversion rules), [0012 Built-ins](../../specs/runtime/0012-Built-InFunctions.md) (`BUILTIN-CONVERT-*`, `BUILTIN-FLOAT-BITS`), [0034 GPU computation](../../specs/runtime/0034-GPUComputation.md) (`GPU-BUFFER-ELEM`, `GPU-DEVICE-NATIVE`) and [0019 FFI](../../specs/compiler/0019-ForeignFunctionInterface.md) (`FFI-NUMERIC-WIDTH`). A change that affects a sized type moves every call site in `src/osprey/examples/`, `src/osprey/packages/` and `src/osprey/tests/` in the same commit.

### GPU failure paths [FAILURE-EXPLICIT]

`toGpu`, `fromGpu`, `gpuIota`, `gpuMap`, `gpuZipWith`, `gpuFold`, `gpuScan`, `gpuFilter`, `gpuGet` and `gpuMatMul` return `Result`, and the corpus, fixture, app and documentation callers handle it. The runtime suites and the IR regressions `gpu_get_checks_readback_before_loading_a_scalar` and `gpu_materialization_checks_readback_before_loading_any_scalar` verify those gates only, not every language caller or real-device failure.

- [ ] Remove the remaining GPU allocation, dispatch, readback and decline panic paths and fabricated empty allocation results; return `Error` and migrate callers. Check: `src/toolchain/compiler/runtime/gpu_*.c` and `osprey-codegen` decline paths hold no abort or exit outside a commented quarantine with its failing test, no failure returns a fabricated empty buffer, and every language caller propagates the producer's `Error`.

### Forced-Metal gate [GPU-DEVICE-NATIVE]

Both ML workload corpus twins (`src/osprey/tests/core/gpu/mlkernels.test.*`) compute in `float32` and pass all 17 cases on the host; on Metal each flavor passed 12 of 17 on 2026-11-12 (Apple M4 Max, gc and arc, zero live ARC objects).

- [ ] Verify cases 8, 11 and 12 under forced Metal after [Draft 7 GPU recovery](../safety/error-model.md).
- [ ] `rowDot` declines in cases 15 and 16: give the kernel a device form.
- [ ] Twin parity on the device: the 2026-11-05 run showed the ML twin declining `degenerate` in cases 10 and 11 where the Default twin compiles it, and the 2026-11-12 run did not; twins must emit identical IR, so find out why they can diverge and add the IR-parity regression.
- [ ] `src/toolchain/compiler/runtime/gpu_shader_tests.c`: the full binary32 scalar-operation oracle, device half loads and stores, and the checked sized-integer operations, bit for bit against the host (spec 0034 lists them as this plan's remaining gates). Then record a forced Metal run of `src/osprey/tests/core/gpu/*` in the spec with the date and device, and run the same gates on OpenCL hardware or record in the spec why it is unavailable.
- [ ] Run the gate in both flavors under gc and arc on Metal and record the gate's device time. Check: `mlkernels.test.*` over `float32` buffers produces the host golden under forced Metal.

### Numeric contract

- [ ] (verify) A complete `cargo test -p osprey-cli` run on the final tree, with `cargo test -p osprey-types -p osprey-codegen` and `cargo clippy -p osprey-types -p osprey-codegen -p osprey-cli --all-targets -- -D warnings` green and `src/toolchain/crates/run_test_corpus.sh` green with goldens under GC, ARC and wasm32. The last complete runs predate the dense-buffer and native-device work.
- [ ] `/spec-check` over GPU 0034 against the implementation and hardware receipts, then cross-check the complete numeric contract across 0004, 0012, 0019, 0034, 0041 and 0043.

### Final verification

- [ ] (verify) Re-run the plan's one-time reviews on the final tree: deslop `top-offenders` over `osprey-codegen` and the C runtime (the pinned Deslop reads the C runtime: [#349](https://github.com/Nimblesite/osprey/issues/349)) under the `.deslop.toml` ceiling; `coverage-thresholds.json` not below `origin/main`; the CI scope, release-gate, skill-link, node-dependency, package-license, package-coverage wiring and Python app-port contracts; `node scripts/ci/verify-no-dead-code.mjs`.
- [ ] Run final `make ci` against the completed implementation, with all required coverage thresholds intact.
- [ ] Run the workflow checks beyond `make ci`, record host-only gaps explicitly, and verify the branch's required root `CI` check is green before integration. Gate: `make ci` green and CI green on the branch.
- [ ] Clean caches and build files left by this plan, and check free disk.

## GPU computation and graphics backends

Contract: [spec 0034](../../specs/runtime/0034-GPUComputation.md). `gpuScan` and `gpuFilter` have device forms; Half A is done and the 2× native-reference gate (Half B) is not.

Device coverage gates:

Arithmetic fault recovery is in the [error-model plan](../safety/error-model.md).

- [ ] Transcendental determinism [FLOAT-IEEE-RESULTS]: one shared host/device `exp`/`ln`/`tanh` (`gpu32_exp`/`gpu32_tanh` in `gpu_device_lib.metal` already agree bit for bit with the host), verified exact across vendors before it is claimed; `gpu_shader_tests.c` proves there is no universal correct rounding.
- [ ] Device-index arithmetic without workarounds: let a kernel take a run-time non-zero divisor without a fault word (`may_fault` in `gpu_runtime.c`) and prove host and device agree.
- [ ] Make the selected device visible: `OSPREY_GPU` unset means the host oracle, so `osprey test` should name the adapter in its summary, with a test for host and Metal.
- [ ] Vendor-neutral substrate checkpoint [GPU-BACKEND-PORTABILITY]: record the shared device representation and launch/transfer interface for Metal, SPIR-V and WebGPU (optional CUDA never determines the common ABI or requires CUDA tooling), with benchmark evidence.
- [ ] CI with and without GPUs: adapter code compiles on its platforms, and hardware lanes verify completed device dispatch and host parity on Apple, AMD, Intel and NVIDIA; a CUDA-only lane cannot close portable GPU delivery.
- [ ] Benchmark gate: within 2× of a native reference on the same GPU at matching precision for the stencil and reduction micro-benchmarks before the device flag is promoted; record the numbers under `src/toolchain/benchmarks/`.

Effect-selected execution:

- [ ] Lexical adapter selection [GPU-DEVICE]: a handler-scoped selector replaces the `OSPREY_GPU` environment bootstrap; unknown selections keep failing in `src/toolchain/compiler/runtime/gpu_selection_tests.c::invalid_case`.
- [ ] Design review against Xie et al. (ICFP 2024) on handler commutation before any device interpretation reorders operations.

Backend coverage and graphics convergence:

- [ ] SPIR-V compute coverage for AMD, Intel and NVIDIA without CUDA: the differential device gates [GPU-BACKEND-PORTABILITY].
- [ ] WebGPU/WGSL backend paired with wasm32 [GPU-BACKEND-PORTABILITY]; WGSL and SPIR-V are one device sublanguage with two spellings.
- [ ] Extend the differential harness (`src/toolchain/crates/run_test_corpus.sh`) so every backend must match the host goldens byte-for-byte.
- [ ] Metal kernel and graphics coverage in macOS CI: compute kernels already reach Metal through `src/toolchain/crates/osprey-codegen/src/gpu_device.rs`; graphics convergence reuses that path and the uniform ABI [`ospgfx_abi.h`](https://github.com/Nimblesite/osprey-examples/blob/main/src/osprey/examples/graphics/ospgfx_abi.h) in osprey-examples.
- [ ] Graphics convergence: a device shader emitter over the extracted-kernel ABI [GPU-KERNEL-EXTRACT], MSL first, with `ospgfx_abi.h`'s slot protocol as the uniform binding. Check: one scene's fragment body written as an Osprey kernel renders a frame byte-identical to the hand-written shader at matched uniforms, and `base.metal` becomes generated output with the hand-written library kept as the differential reference.
- [ ] When convergence lands, add `[GFX-HOST-PORTABLE]` to [GraphicsBackends](../../specs/runtime/GraphicsBackends.md) and reference `[GFX-ABI]`, `[GFX-SHADER-LIB]` and `[GFX-UNIFORMS]` from the implementing code.

Graphics plumbing (the WinUI scene window, for [Osprey Native's WinUI host plan](https://github.com/Nimblesite/osprey-native/blob/main/docs/plans/winui-host.md)):

- [ ] Draw the three scenes on a hardware Direct3D 12 adapter and compare a frame with the Mac's at matched uniforms, the only proof of the cbuffer packing and matrix order.
- [ ] WinUI window: `OspreyHost.exe --scene <scene.dll>` with a `SwapChainPanel`, the `ospgfx_host_bind` callbacks (attach, state, title), a composition swap chain (`CreateSwapChainForComposition`), the scene loop on its own thread and the WARP fallback; `make -C src/toolchain/targets/macos graphics SCENE=kali` on Windows builds the scene DLL, bridge and host.
- [ ] Extend `src/toolchain/crates/osprey-cli/tests/graphics_scenes/frame.rs`: stub `CreateSwapChainForComposition` and the host callbacks; injected-failure cases for a failed attach, a closed window and a resize.
- [ ] Thread test: the ARC runtime on Windows must not assume a particular thread.
- [ ] osprey-examples: a graphics smoke (`OSPREY_GFX_FRAMES=120`) renders each scene and fails on a single-colour frame.
- [ ] Delete the Win32 window path (osprey-examples' `src/osprey/examples/graphics/ospgfx_d3d12_window.c` and the message pump) once the WinUI window renders; update that example's README.
- [ ] osprey-native: add the graphics job to its Windows CI: fxc every entry, the bridge with `-Wall -Werror`, a drift guard and a 120-frame WARP smoke of all three scenes.

Autodiff and schedules:

- [ ] Autodiff design spike: Enzyme-style AD over the emitted IR against a source-level categorical core (Elliott, ICFP 2018) with Dex's parallelism-preserving accumulation and Slang.D's differentiable-type safety; a design doc before any surface.
- [ ] Built-in automatic differentiation, on the CPU first and then on every device: the compiler derives, from a named function on `float`s, an ordinary function that returns its gradient. 🛑 [TYPES-DISCIPLINE-STRUCTURAL](../../specs/language/0050-TypeDisciplines.md#the-existing-language-is-untouched-types-discipline-no-harm) binds it: no dual number type a program can see, no `Differentiable` constraint and no change to unification.
  - **Fit:** a gradient over `float`s, lists of `float`s and records whose fields are all `float` has the type of its input, so it needs no new type rule. Two forms do not fit and are refused: a gradient of a record with other fields, whose type would have to be computed from the input's, and the derivative of a function known only at run time, which Hindley-Milner types cannot see inside.
  - Correct by construction: the derivative rule of each operation is stated and settled once in Lean over the reals, and the compiler's rule table is generated from it, so an operation without a rule has no derivative and is refused. Rounding is outside the rule and the docs say so.
  - Check: gradients agree with exact derivatives worked out by hand and with central differences on generated inputs, under GC, ARC and wasm32; a function with a step that has no derivative is refused by name.
- [ ] Optional typed schedule layer (Halide/Exo separation), algorithm untouched; CuTe/ThunderKittens tile semantics as the expressiveness bar.
- [ ] Publish the device sublanguage's type-and-effect rules (PLDI/ICFP/ARRAY) once the stages above are implemented.

MLIR investigation (decides only, and builds nothing; MLIR may be a backend but never changes source semantics [STAGE-DIALECT-INDEPENDENT], and the goal is the simplest design that keeps the hand-rolled path's fine-grained control):

- [ ] Map every device construct to an upstream dialect and record each gap: `gpuMap`/`gpuZipWith` → `linalg.generic`, `gpuFold` → `linalg.reduce`, `gpuScan`/`gpuFilter` → `scf` + `gpu` (or say why not), `gpuMatMul`/`gpuMatMulQuant` → `linalg.matmul`, and buffers → `memref`/`tensor` with [GPU-BUFFER-RESIDENT] residency.
- [ ] Checked arithmetic: design `osprey.checked_*` ops whose conversion lowers to overflow-flagged `arith` plus the `try` exit to `Error`, so [ARITH-TOTAL] holds on every device (the one construct with no upstream equivalent).
- [ ] Prototype: lower one admitted kernel (a `gelu` map) and one product through `linalg → scf.parallel → gpu → nvvm/spirv`, and diff the output against the host goldens and the current Metal path.
- [ ] Measure dispatch count and device time per kernel against the recorded dispatch baseline; `linalg` fusion and tiling are the main reason to switch, so the prototype must show them.
- [ ] Speed gate, head to head: benchmark both lowerings of every admitted kernel shape in `src/osprey/tests/core/gpu`, `gpuMatMul`/`gpuMatMulQuant` at the recorded shapes, and a whole model pass on the same GPU at matched precision, with repeated runs and variance committed under `src/toolchain/benchmarks/`. A construct moves to MLIR only when MLIR matches or beats the hand-rolled path; a kept hand-rolled lowering cites its measurement.
- [ ] Cost: build and ship size of the MLIR C++ libraries, Rust access through [`melior`](https://github.com/raviqqe/melior) or the C API, the Windows (MSVC) and wasm32 toolchains, and CI time; the release (Shipwright, Homebrew, Scoop) must not need a user-installed LLVM/MLIR.
- [ ] Metal, which MLIR has no target for: decide between SPIR-V → MSL (SPIRV-Cross) and keeping the Metal emitter, and measure the cost against today's native path on Apple GPUs.
- [ ] Where MLIR enters the pipeline: (a) a GPU-only backend fed from the typed AST at the kernel-extraction seam [GPU-KERNEL-EXTRACT], (b) an Osprey dialect for the whole program with effects, handlers and static discharge as conversion passes [EFFECTS-STATIC-DISCHARGE], or (c) MLIR types and ops carried in the AST. Test (a) first; (c) couples the language core to a C++ framework.
- [ ] Replace or allow both: pick the simplest of (1) MLIR lowers everything and custom kernels are dialect ops with their own lowering, or (2) layered, where MLIR lowers the standard constructs and a narrow escape hatch keeps the hand-rolled emitter for what it cannot express or tune well. Every construct keeps exactly one lowering; a selectable parallel path is ruled out as duplication.
- [ ] Escape-hatch criteria, if layered: name the constructs that keep the hand-rolled emitter and the measured reason for each; prove that a new custom kernel needs no change to the MLIR path and that removing the escape hatch would lose something real.
- [ ] Decision record: the chosen shape, the measurements behind it and the files deleted; a construct MLIR wins loses its hand-rolled lowering in the same change.

Settled constraints: no signed 64-bit division on a device (divide unsigned magnitudes only), and never a Metal device across `fork`; a kernel's captures decide its device form, and a device run's recorded reason explains an abort; a new combinator sits on the existing chassis (`kernel_of`, `map_into`, `reduction`, `kernel_loop`) with `gpu::is_scalar` as the element rule, and new lowering goes in a new module beside `src/toolchain/crates/osprey-codegen/src/gpu/buffer.rs`, cache-keyed through `test_cache_key` in `src/toolchain/crates/osprey-cli/src/executable_cache.rs`; `GOLDEN_MIN` and `GPU_MODE_MIN` in `run_test_corpus.sh` are never lowered; twins emit identical IR and goldens are byte-exact under GC, ARC and wasm32; `base/base.osp` and every `scene.osp` stay byte-identical across backends, `ospgfx_abi.h`'s static-inline helpers are included with `-I` and never pasted, and the bridge stays `-Wall -Werror`.
