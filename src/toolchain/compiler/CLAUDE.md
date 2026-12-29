# CLAUDE.md — src/toolchain/compiler/

The Osprey compiler itself is the Rust workspace in `src/toolchain/crates/` (built with
`cargo`, binary `target/release/osprey`). See the root [AGENTS.md](../../../AGENTS.md)
for all build commands, architecture, and development rules.

Pipeline: tree-sitter parse (`osprey-syntax`, grammar in `src/toolchain/tree-sitter-osprey/`) → AST
(`osprey-ast`) → HM inference (`osprey-types`) → LLVM IR (`osprey-codegen`) → CLI (`osprey-cli`).

This directory contains the C runtime that stayed behind after the Go → Rust
migration:

## Contents

- `runtime/` - Pure-C runtime libraries (fibers, HTTP/WebSocket, system, string,
  list/map, JSON, FFI, terminal). Linked by `osprey --run` as
  `libfiber_runtime_<backend>.a` / `libhttp_runtime_<backend>.a`.

Example programs and golden tests live at the top-level
[`../../osprey/examples/`](../../osprey/examples): `src/osprey/tests/` (each program matches its
`.expectedoutput` in the differential harness `src/toolchain/crates/run_test_corpus.sh`, run
by `make test` under every memory backend and by `make -C src/toolchain/website wasm` on wasm32) and
`src/osprey/examples/failscompilation/` (programs the compiler must reject).

## Building

The C runtime is built by the root Makefile (`make build` runs the internal
`_runtime` helper): objects and archives land in `src/toolchain/compiler/bin/`, and the
archives are copied to `src/toolchain/compiler/lib/`.

## C Runtime Rules

- Compiled with maximum warning levels and security hardening
  (`-D_FORTIFY_SOURCE=2`, `-fstack-protector-strong`, `-ftrapv`, `-Werror`)
- All warnings are errors; keep it that way
- HTTP/WebSocket runtime requires OpenSSL

## Example (Test) Rules

- **PREFER EXPANDING EXISTING EXAMPLES** - don't add new overlapping files
- Mix many language constructs per example; keep them concise
- **NO CONSECUTIVE PRINT CALLS** - use string interpolation
- **NO REDUNDANT TYPE ANNOTATIONS — LEAN ON INFERENCE** - Hindley-Milner
  infers parameter types, return types, and lambda parameter types. Leave them
  off. `fn add(a, b) = a + b`, never `fn add(a: int, b: int) -> int = a + b`.
  Keep an annotation ONLY when the compiler cannot infer it (empty literal with
  no context, `extern`/ambiguous return, or unconstrained type variable). A
  return annotation never erases `Result<T, E>`; use `match` or `?:` to handle
  it. Rule of thumb: if deleting the annotation still compiles and the
  `.expectedoutput` is unchanged, it was redundant — delete it.
