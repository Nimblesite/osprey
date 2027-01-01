---
layout: page
permalink: /docs/installation/
title: "Install and run Osprey on macOS, Linux and Windows"
description: "Install Osprey and clang on macOS, Linux or Windows, then compile and run your first program. Or run Osprey online with no install."
tags:
- installation
- llvm
- clang
- getting-started
---

{% from "native-capture.njk" import capture, clip %}

# Installing Osprey

To run Osprey online with no install, open the [Playground](/playground/).

## Recommended: the VS Code extension

**[Install in VS Code](vscode:extension/nimblesite.osprey)** or see its [Marketplace listing](https://marketplace.visualstudio.com/items?itemName=nimblesite.osprey).

```sh
code --install-extension nimblesite.osprey
```

It also runs in Antigravity, Cursor, Windsurf and other VS Code-based editors, through Open VSX: **[Install in Cursor](cursor:extension/nimblesite.osprey)**, **[Install in Windsurf](windsurf:extension/nimblesite.osprey)**, or search for Osprey in your editor's Extensions panel. See its [Open VSX listing](https://open-vsx.org/extension/nimblesite/osprey).

It includes the compiler, language server and package manager. To run native programs, add [LLVM/clang](#command-line).

## Zed

Osprey is not in Zed's extension marketplace yet, so you install it from source. You need the [`osprey` command](#command-line) on your `PATH` and Rust from [rustup](https://rustup.rs).

```sh
GIT_LFS_SKIP_SMUDGE=1 git clone --depth 1 https://github.com/Nimblesite/osprey
cd osprey/src/toolchain/zed-extension
make prepare
rustup target add wasm32-wasip2
```

In Zed, open the command palette, run **zed: install dev extension** and choose that `zed-extension` folder.

{{ clip("osprey-zed", "Zed installing the Osprey extension, showing a function's type on hover, marking a misspelled name as an error, then running the program in its terminal", "Install the extension, hover for a type, fix a mistake, run the program. Your first build takes longer than this one.", 1280, 720) }}

Zed shows errors, types, completions and definitions for every flavor. Syntax highlighting covers the Default flavor only.

## Command line

Install **LLVM/clang first**, then the **Osprey compiler**. Osprey emits LLVM IR and invokes `clang` to link native programs; release packages include the compiler and C runtime archives, **not LLVM**. A missing compiler produces `clang: command not found` or `failed to spawn C compiler`.

## What Osprey needs

| Task | Required tools |
|------|----------------|
| Compile & run native programs | `clang` (a full LLVM clang, **15 or newer**) |
| Compile & link on Windows | A MinGW-compatible `clang` and MinGW runtime libraries; Scoop installs `llvm` and `mingw` |
| Native HTTP or WebSocket programs | OpenSSL libraries (`libssl` and `libcrypto`) available to the linker |
| Compile to WebAssembly (`--target=wasm32`) | `clang`, `wasm-ld` (from `lld`), a WASI sysroot |
| Debug info (`--debug`, DWARF line tables) | LLVM **19 or newer** recommended |

Use your platform's current LLVM; no exact version match is required.

Native HTTP and WebSocket programs additionally link OpenSSL, even when they use plain HTTP or `ws://`. On macOS, install it with `brew install openssl@3`; the compiler checks the standard Homebrew library paths. On Debian/Ubuntu, use `sudo apt-get install libssl-dev`; on Fedora/RHEL, `sudo dnf install openssl-devel`; on Arch, `sudo pacman -S --needed openssl`. Windows needs OpenSSL libraries compatible with the MinGW toolchain and discoverable by its linker; the Scoop dependencies listed below do not install them. Programs without HTTP or WebSocket calls do not require OpenSSL.

## macOS

Apple's Xcode Command Line Tools supply clang for native programs:

```bash
xcode-select --install
```

For WebAssembly, debug info or IR incompatibilities, install current LLVM:

```bash
brew install llvm
```

Homebrew's `llvm` is **keg-only** — its `clang` is deliberately kept off your
`PATH` so it does not shadow Apple's. Point Osprey at it in one of two ways:

```bash
# Option A — put Homebrew LLVM ahead of Apple's clang for this shell:
export PATH="$(brew --prefix llvm)/bin:$PATH"

# Option B — leave PATH alone; tell Osprey which compiler to use per-invocation:
OSPREY_CC="$(brew --prefix llvm)/bin/clang" osprey app.osp --run
```

Then install the compiler:

```bash
brew install nimblesite/tap/osprey
```

## Linux

Install `clang`, `llvm`, and (for WebAssembly) `lld` from your distribution:

```bash
# Debian / Ubuntu
sudo apt-get update && sudo apt-get install -y clang llvm lld

# Fedora / RHEL
sudo dnf install -y clang llvm lld

# Arch
sudo pacman -S --needed clang llvm lld
```

Osprey is distributed for Linux via the Homebrew tap (or the release tarball):

```bash
brew install nimblesite/tap/osprey
```

## Windows

Osprey uses `clang` to compile and link. The Windows release includes a C runtime that Clang built for MinGW-w64, so Osprey passes `--target=x86_64-w64-windows-gnu` on every `clang` call: a stock LLVM clang, which defaults to the MSVC target, then links the MinGW libraries, including winpthreads, with no wrapper script. Scoop installs `llvm` and `mingw` (POSIX/UCRT MinGW-w64 with winpthreads) as dependencies of `osprey`:

```powershell
scoop bucket add nimblesite https://github.com/Nimblesite/scoop-bucket
scoop install osprey
```

If you install Osprey another way, install the toolchain yourself:

```powershell
scoop install llvm mingw
```

Or install the official [LLVM release](https://github.com/llvm/llvm-project/releases)
and a MinGW-w64 toolchain, with `clang.exe` and `gcc.exe` on your `PATH`.

{{ capture("/assets/images/guides/python-hello.png", "After setup, run a greeting with Osprey. This Playground capture uses a local native compiler adapter.", "After setup, run a greeting with Osprey. This Playground capture uses a local native compiler adapter.", 1440, 920) }}

## Verify the toolchain

After installing, confirm `clang` resolves and is a full LLVM clang:

```bash
clang --version
```

## Run an Osprey program

Save a program in a file, then compile and run it with `--run`:

```bash
echo 'fn main() = print("Osprey is installed")' > hello.osp
osprey hello.osp --run
```

You should see `Osprey is installed`. Next, [write your first app](/docs/my-first-app/).

## Debugging in VS Code

Install the Osprey extension and LLDB, including its `lldb-dap` executable. Open an `.osp` or `.ospml` file, set a breakpoint and press **F5**. The extension builds a native debug executable and launches LLDB-DAP. If the adapter is outside your `PATH`, set `osprey.debug.lldbDapPath` to its full path in VS Code settings.

Native debugging exposes primitive parameters, initialized locals, captures, shared mutable cells and expandable records, including inside handlers and host-executed GPU kernels. Collections, unions, Results and closures still need dedicated displays; optimized-away value reporting remains unfinished. See the [debugger contract](/spec/0021-debugger/) for scope and source-mapping details.

To build a debug executable from the command line:

```bash
osprey hello.osp --debug --debug-opt=none --compile --debug-out hello-debug --debug-preserve-ir
```

This keeps the executable and its generated IR (`hello-debug.ll`) for inspection. Add `"preserveArtifacts": true` to a VS Code launch configuration to keep the IR from an editor build, or set `"compilerPath"` to select a compiler for that launch. Editor launches always build without optimization. Optimized debugging and heap inspection are still planned; unsupported CLI modes report an error.

For programs that read input, add `"console": "integratedTerminal"` to the launch configuration. `"externalTerminal"` uses VS Code’s configured external terminal. Both terminal modes require LLDB-DAP 21 or newer; an older or unrecognised adapter produces a clear error. The default `"internalConsole"` displays output in the Debug Console and does not provide stdin.

## The `OSPREY_CC` override

Select a specific compiler with `OSPREY_CC`. On Windows, it must match the runtime archive, which is built for MinGW-w64:

```bash
OSPREY_CC=/opt/homebrew/opt/llvm/bin/clang osprey app.osp --run
```

## Choosing GC or ARC

Native builds default to a tracing garbage collector (GC): it skips reference-count updates and frees unreachable values later, with occasional pauses. `--memory=arc` frees each value as soon as its last owner drops it, with no pauses. Neither is faster for every program, so measure yours. **Windows needs ARC**, and so do programs whose fibers allocate on several threads. WebAssembly, mobile and Python-library targets always use ARC. See the [memory contract](/spec/0018-memorymanagement/#backend-selection-mem-backends).

## Troubleshooting

- **`library not found for -lssl` / `cannot find -lssl` or `-lcrypto`** — install the OpenSSL libraries listed above for HTTP/WebSocket programs. On Windows, match the libraries to the MinGW toolchain.
- **`clang: command not found` / `failed to spawn C compiler`** — LLVM is not
  installed, or its `clang` is not on your `PATH`. Install it (above) or point
  `OSPREY_CC` at a working `clang`.
- **Homebrew says `osprey` is installed but compiling fails** — Homebrew's
  `llvm` is keg-only. Add `$(brew --prefix llvm)/bin` to your `PATH`, use
  `OSPREY_CC`, or install the Xcode Command Line Tools for Apple's clang.
- **An IR / bitcode version error when compiling** — your `clang` is older than
  the IR Osprey emits. Install a current LLVM and select it with `PATH` or
  `OSPREY_CC`.
- **WebAssembly build can't find `wasm-ld`** — install `lld` (`brew install lld`
  on macOS, your distro's `lld` package on Linux). See the
  [WebAssembly studio](/wasm/) to try Wasm in the browser.

## Run Osprey online

The [Playground](/playground/) compiles and runs Osprey in your browser, with no server.

{{ capture("/assets/images/guides/playground-run.png", "The Playground running an Osprey ML effects program compiled to WebAssembly in the browser.", "The Playground compiled and ran this Osprey ML program in the browser, with no server.", 1440, 920) }}
