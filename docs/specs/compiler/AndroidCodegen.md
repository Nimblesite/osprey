# Android code generation

The corresponding AndroidTarget contract is [here](../platforms/0039-AndroidTarget.md).

## Platform selection [ANDROID-TARGET-TRIPLE]

| CLI target | NDK target triple | Android ABI | Minimum API |
| --- | --- | --- | --- |
| `android-arm64` | `aarch64-linux-android26` | `arm64-v8a` | 26 |
| `android-x64` | `x86_64-linux-android26` | `x86_64` | 26 |

The archive must match the host application's ABI. The initial targets do not produce 32-bit ARM or x86 artifacts. The NDK documents the [target triple and API suffix convention](https://developer.android.com/ndk/guides/other_build_systems).

## Compiler options [ANDROID-TARGET-OPTIONS]

```sh
osprey app.osp --compile --target=android-arm64 -o libApp.a --memory=arc
osprey app.osp --compile --target=android-x64 -o libApp.a --memory=arc
```

Compilation emits the requested `.a` and sibling `.h`; other output extensions fail. ARC is the default backend and can be selected explicitly with `--memory=arc`. Compile-time ownership selects the ownership archive. Tracing GC, native debugger/profiler flags, and `--run` are rejected. Android GC does not provide the required native data-root scan. The target checks also apply to `--check` and `--llvm`, before any external tool invocation.

## C function boundary [ANDROID-HOST-ABI]

The shared mobile ABI exposes the entry source's functions with fully resolved scalar signatures as `osprey_<name>`, replacing namespace separators with underscores. The scalar mappings and synchronous borrowing contract are the same as [the iOS C boundary](iOSCodegen.md#c-function-boundary-ios-host-abi): `int64_t`, `double`, C `bool`, UTF-8 `const char *`, and return-only `void` for `Unit`. Boolean attributes follow the selected Android ABI. Invalid names, collisions, unsupported extern signatures, and independently unhandled exported-function effects are compile errors.

`--entry-only` exposes only `osprey_main` for a host that does not call any other Osprey function. The corpus harness uses it; application archives still export and check their scalar functions by default.

## Entry and lifetime [ANDROID-TARGET-ENTRY]

`osprey_main()` initializes the library once, retains its status, and preserves application globals for subsequent calls. The host serializes all Osprey calls and copies returned strings while input borrows remain valid and before the next call. After copying, it calls `osprey_release_string(pointer)` exactly once; it must never use libc `free` on that pointer. Host ABI version `1`, reported by `osprey_host_abi_version()`, copies borrowed import strings into Osprey-managed memory as specified by [the shared import contract](iOSCodegen.md#calling-the-host-ios-host-imports). ARC reclaims internal values when their last owner is released. Application globals remain owned by the library; library teardown is not part of this contract. `--entry-only` releases program globals on return, and the corpus requires zero live ARC allocations.

Records, collections, closures, and effect handlers remain internal. A scalar wrapper can expose them as an application-defined protocol. The sample uses ordinary UTF-8 byte arrays across JNI so Java's modified UTF-8 string convention cannot corrupt Osprey strings; see Android's [JNI string guidance](https://developer.android.com/ndk/guides/jni-tips).

## Target capability checks [ANDROID-TARGET-CAPABILITIES]

Multi-shot (`many`) continuations, and every effect a `many` region captures, are compiled to ordinary closures and are supported, exactly as on [WASM](0022-WebAssemblyTarget.md#multi-shot-continuations-wasm-target-effects-many) ([MULTI-WASM-MANY](../language/0017-AlgebraicEffects.md)). Under the [target error model](../../plans/error-model.md), `try` and `control abort -> never` run without capturing a continuation ([`abort_needs_no_continuation`](../../research/error-model-evidence/SpecConsistencyProofs.lean)); only `once` outside every `many` region and unavailable native process, HTTP, and WebSocket operations are rejected (shipped archives still reject `abort` outside `many` until Draft 7 lands). Diagnostics identify the target and offending operation before LLVM or linking. The same rules apply to WASM and iOS.

Callable value handlers, block-scoped value handlers, and effects eliminated during compilation remain usable. Platform networking is provided by the host through the C ABI or an application command protocol. Explicit scalar host imports remain legal; the final Android application link must provide their implementations.

## Compile and link [ANDROID-TARGET-LINK]

The driver locates the Android NDK through `ANDROID_NDK_HOME` or `ANDROID_NDK_ROOT`, otherwise through the installed SDK. SDK discovery supports `ANDROID_HOME` and `ANDROID_SDK_ROOT`. It lowers LLVM with the NDK clang for the selected API and combines the application object with its matching runtime archive. Missing SDK, NDK, runtime, or toolchain prerequisites fail with setup diagnostics.
