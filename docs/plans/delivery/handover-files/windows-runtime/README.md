# The C runtime proofs on each release target

Checked on 27 December 2026 at 29eb9a5f, with clang 21.1.8. Nothing here is on the branch, and no proof file was changed.

## Windows x64

Clang 21 on Linux compiles the whole runtime for `x86_64-w64-windows-gnu`, using MSYS2's own header packages. The three warnings below have to go first, because the release build treats warnings as errors.

For the seven objects that the proofs read:

- The build uses the same flags on every system, so this is the IR that a Windows release would build once it uses this compiler. Today's release uses GCC.
- The machine code of the archive object is the machine code of that IR. One function differs, `osprey_run_argv` in `system_runtime.c`, and no proof is about it.

| Proofs | Result on the Windows IR |
|---|---|
| `EmittedArcRuntime`, `EmittedArcCount`, `EmittedArcLiveCounters` | Accepted |
| `EmittedOwnershipRuntime` | Accepted |
| `EmittedProcessStatus`, `EmittedProcessRules` | Accepted |
| `EmittedHostRules`, `EmittedFfiRules` | Accepted |
| `EmittedListRules`, `EmittedFlatListRules`, `EmittedFlatListGrowth` | Accepted |
| `EmittedFiberLifetime` | Accepted |
| `EmittedDeadlineRuntime`, `EmittedDeadlineReached`, `EmittedDeadlineCalls` | Refused |

Three gates turn inlining off on every system (`arc-ir-lean` for most of its functions, `ownership-runtime-ir-lean` and `deadline-runtime-ir-lean`), so what they prove is each function compiled alone, not the archive's own copy.

For every accepted proof, the Lean translation of the Windows IR is identical to the Linux one, so the same theorems are about both. I ran only Lean's check. I didn't run the planted breaks or the replays in Osprey's kernel for Windows.

The deadline proofs name `clock_gettime`. Windows reads `QueryPerformanceCounter` instead, so it has its own proofs, in `EmittedWindowsDeadline.lean`. They cover the polls, `finally` and the commit, and not the function that sets the cutoff.

## Linux x64: the deadline proofs fail too

The same three deadline files fail on the Linux IR here. The unchanged `deadline-release-ir-lean.sh` stops at `EmittedDeadlineReached.lean:160`.

- `EmittedDeadlineRuntime.clock_error_is_zero` says that a clock that can't be read gives 0. Since 3d1633f0 the C gives the largest number instead (`FIBER_CLOCK_FAILED`), which ends the wait.
- `deadline_reached_exact`, `commit_result_exact` and `deadline_expired_exact` also fail. The C is right and the proofs are out of date: `../deadline-proofs/README.md` has the cause, the correct claims and tested patches.

## macOS arm64

Not possible here. The first header the runtime includes comes from Apple's SDK, and Clang stops there. It needs a Mac, or the SDK on a machine that may have it. The published macOS archives also name no compiler, and the score tool can't count a target without one.

## What the Windows build needs

Three warnings, each from a macro in MSYS2's headers. GCC doesn't report them.

| Place | Warning | Cause |
|---|---|---|
| `runtime/effects_coro.c:209` | `-Wcast-qual` | `pthread_cleanup_push` casts away a `const` |
| `runtime/http_server_request.c:225` | `-Wsign-compare` | `FD_SET` compares an `int` with a `SOCKET` |
| `runtime/http_server_request.c:386` | `-Wsign-compare` | The same |

Passing `FD_SET` a `SOCKET` on Windows should settle the last two. The first needs a cleanup that doesn't use that macro on Windows. Neither is tried.

MSYS2 now ships clang 23, not 21, and the score tool compares the compiler's full version text. So the simplest way is to build the Windows archives on Linux with the proofs' own clang:

1. `release.yml`: a Linux job builds the archives with `clang-21 --target=x86_64-w64-windows-gnu`, `llvm-ar-21` and `UNAME_S=MINGW64_NT`, and uploads them. The Windows build step at line 215 (`make _runtime CC=gcc AR=ar ...`) downloads them instead. That job needs the MSYS2 packages `headers`, `winpthreads`, `libwinpthread` and `openssl`, each pinned by version and hash.
2. `ci-windows.yml`, lines 68 to 88: the runtime steps that pass `CC=gcc` use the same archives. The C suites have to run on Windows, so they still need a compiler there.
3. `scripts/ci/preflight.test.mjs:175` expects the `CC=gcc` line and changes with it.

Not known until Windows CI runs: whether programs link against these archives, and whether they work.

## Run it again

`prove-target.sh <lin|win> <gate> [host|ffi]` runs a gate up to its Lean check with another compiler. It's a scratch script: it expects the compiler wrappers and a built `ir_lean` in `/tmp/bm`.
