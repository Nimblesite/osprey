# Osprey in the browser

The samples that the [playground](https://www.ospreylang.dev/playground/) opens, and the files that run them. Each sample is the same program in every syntax, and prints the same output in all of them.

- **`hello.*`**: a one-screen tour of the language.
- **`studio.*`**: a database. Osprey prints a schema, its rows, some queries and its own totals; the playground loads them into SQLite and compares the totals.
- **`orrery/`** and **`ferroui/`**: apps drawn by FerroUI.

The design is in [the WebAssembly target's specification](../../../../docs/specs/compiler/0022-WebAssemblyTarget.md).

## Prerequisites

- `clang` with the wasm32 backend (any recent LLVM)
- `wasm-ld` — from LLVM's `lld` (`brew install lld`, or `apt-get install lld`)
- A WASI sysroot — `brew install wasi-libc`, or the
  [wasi-sdk](https://github.com/WebAssembly/wasi-sdk). Override the autodetected
  location with `OSPREY_WASI_SYSROOT=/path/to/wasi-sysroot`.
- `node` (for the smoke tests) and, optionally, `wasmtime` (for `--run`).

## Build and run

```sh
make website                                 # the playground, at http://localhost:8080/playground/
make -C src/toolchain/website wasm           # compile every sample in every syntax and check its output
osprey src/osprey/examples/wasm/hello.osp --run
osprey src/osprey/examples/wasm/hello.osp --target=wasm32 --run    # uses wasmtime
```

## What works / what doesn't

The target is `wasm32-wasip1`; libc (malloc, `sprintf`, `printf`/`puts` → WASI
`fd_write`) comes from wasi-libc, so the portable runtime subset — allocator,
strings, lists, maps, JSON, substituting effects — runs unchanged. Fibers/`spawn`,
explicit effect resumption, HTTP/WebSocket, process APIs, terminal APIs, and
general FFI are rejected by the compiler before LLVM emission. The supplied
browser bridge remains available. File and input access depends on the WASI
host's capabilities.
