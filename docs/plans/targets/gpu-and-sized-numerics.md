# GPU computation, graphics backends and sized numerics

**Open issues:** [#346](https://github.com/Nimblesite/osprey/issues/346) GPU and staged-effects spec and coverage gaps · [#368](https://github.com/Nimblesite/osprey/issues/368) Windows GC: garbage GPU buffer length

Contract: [spec 0034 GPU computation](../../specs/runtime/0034-GPUComputation.md), [graphics backends](../../specs/runtime/GraphicsBackends.md) and the numeric contract in [the type system](../../specs/language/0004-TypeSystem.md). The other targets are in [the compile targets plan](compile-targets-and-code-generation.md).

## Sized numeric types and native device arithmetic

Eight sized types exist beside `int` and `float` as ordinary primitives, `GpuBuffer<T>` stores `T` at its own width, and a `float32` kernel runs native binary32 on the device, bit for bit the host's result for `+ - * /`, `sqrt` and the comparisons; nothing widens silently and the emulation builtins are gone. The types, host arithmetic, dense buffers, device dialect, loaders and FFI are landed. What remains is the GPU failure-path migration under [FAILURE-EXPLICIT], the forced-Metal gate on the ML workloads, and the final verification.

Specs: [0004 Type System](../../specs/language/0004-TypeSystem.md) (`TYPE-NUMERIC-*`, with the type table and the literal, overflow and conversion rules), [0012 Built-ins](../../specs/runtime/0012-Built-InFunctions.md) (`BUILTIN-CONVERT-*`, `BUILTIN-FLOAT-BITS`), [0034 GPU computation](../../specs/runtime/0034-GPUComputation.md) (`GPU-BUFFER-ELEM`, `GPU-DEVICE-NATIVE`) and [0019 FFI](../../specs/compiler/0019-ForeignFunctionInterface.md) (`FFI-NUMERIC-WIDTH`). A change that affects a sized type moves every call site in `src/osprey/examples/`, `src/osprey/packages/` and `src/osprey/tests/` in the same commit. Out of scope, owned by [the local coding model plan](local-coding-model-and-agent.md): memory-mapped weight buffers, block-quantized weights and the single-owner mutable state buffer.

### GPU failure paths [FAILURE-EXPLICIT]

`toGpu`, `fromGpu`, `gpuIota`, `gpuMap`, `gpuZipWith`, `gpuFold`, `gpuScan`, `gpuFilter`, `gpuGet` and `gpuMatMul` return `Result`, and the corpus, fixture, app and documentation callers handle it. The runtime suites and the IR regressions `gpu_get_checks_readback_before_loading_a_scalar` and `gpu_materialization_checks_readback_before_loading_any_scalar` verify those gates only, not every language caller or real-device failure.

- [ ] Remove the remaining GPU allocation, dispatch, readback and decline panic paths and fabricated empty allocation results; return `Error` and migrate callers. Check: `src/toolchain/compiler/runtime/gpu_*.c` and `osprey-codegen` decline paths hold no abort or exit outside a commented quarantine with its failing test, no failure returns a fabricated empty buffer, and every language caller propagates the producer's `Error`.

### Forced-Metal gate [GPU-DEVICE-NATIVE]

Both ML workload corpus twins (`src/osprey/tests/core/gpu/mlkernels.test.*`) compute in `float32` and pass all 17 cases on the host; on Metal each flavor passed 12 of 17 on 2026-11-12 (Apple M4 Max, gc and arc, zero live ARC objects).

- [ ] Verify cases 8, 11 and 12 under forced Metal after [Draft 7 GPU recovery](../safety/error-model.md).
- [ ] `rowDot` declines in cases 15 and 16: give the kernel a device form.
- [ ] Twin parity on the device: the 2026-11-05 run showed the ML twin declining `degenerate` in cases 10 and 11 where the Default twin compiles it, and the 2026-11-12 run did not; twins must emit identical IR, so find out why they can diverge and add the IR-parity regression.
- [ ] `src/toolchain/compiler/runtime/gpu_shader_tests.c`: the full binary32 scalar-operation oracle, device half loads and stores, and the checked sized-integer operations, bit for bit against the host (spec 0034 lists them as this plan's remaining gates). Then record a forced Metal run of `src/osprey/tests/core/gpu/*` in the spec with the date and device, and run the same gates on OpenCL hardware or record in the spec why it is unavailable.
- [ ] Run the gate in both flavors under gc and arc on Metal and record the GPT-2 token time the gate requires. Check: `mlkernels.test.*` over `float32` buffers produces the host golden under forced Metal.

### Numeric contract

- [ ] (verify) A complete `cargo test -p osprey-cli` run on the final tree, with `cargo test -p osprey-types -p osprey-codegen` and `cargo clippy -p osprey-types -p osprey-codegen -p osprey-cli --all-targets -- -D warnings` green and `src/toolchain/crates/run_test_corpus.sh` green with goldens under GC, ARC and wasm32. The last complete runs predate the dense-buffer and native-device work.
- [ ] `/spec-check` over GPU 0034 against the implementation and hardware receipts, then cross-check the complete numeric contract across 0004, 0012, 0019, 0034, 0041 and 0043.

### Final verification

- [ ] (verify) Re-run the plan's one-time reviews on the final tree: deslop `top-offenders` over `osprey-codegen` and the C runtime (the pinned Deslop reads the C runtime: [#349](https://github.com/Nimblesite/osprey/issues/349)) under the `.deslop.toml` ceiling; `src/osprey/tests/coverage-thresholds.json` not below `origin/main`; the CI scope, release-gate, skill-link, node-dependency, package-license, package-coverage wiring and Python app-port contracts; `node scripts/ci/verify-no-dead-code.mjs`.
- [ ] Run final `make ci` against the completed implementation, with all required coverage thresholds intact.
- [ ] Run the workflow checks beyond `make ci`, record host-only gaps explicitly, and verify the branch's required root `CI` check is green before integration. Gate: `make ci` green and CI green on the branch.
- [ ] Clean caches and build files left by this plan, and check free disk.

## GPU computation and graphics backends

Contract: [spec 0034](../../specs/runtime/0034-GPUComputation.md). `gpuScan` and `gpuFilter` have device forms; GPT-2 runs every kernel and product on the selected device; Half A is done and the 2× native-reference gate (Half B) is not.

Device coverage gates:

Arithmetic fault recovery is in the [error-model plan](../safety/error-model.md).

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
- [ ] When convergence lands, add `[GFX-HOST-PORTABLE]` to [GraphicsBackends](../../specs/runtime/GraphicsBackends.md) and reference `[GFX-ABI]`, `[GFX-SHADER-LIB]` and `[GFX-UNIFORMS]` from the implementing code.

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
- [ ] Checked arithmetic: design `osprey.checked_*` ops whose conversion lowers to overflow-flagged `arith` plus the `try` exit to `Error`, so [ARITH-TOTAL] holds on every device (the one construct with no upstream equivalent).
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
