---
trigger: glob
description: "Rust, C runtime and the compiler pipeline"
globs: "src/toolchain/**/*.rs, src/toolchain/**/Cargo.toml, src/toolchain/compiler/runtime/**, src/toolchain/tree-sitter-osprey/**"
paths:
  - "src/toolchain/**/*.rs"
  - "src/toolchain/**/Cargo.toml"
  - "src/toolchain/compiler/runtime/**"
  - "src/toolchain/tree-sitter-osprey/**"
---

# Rust, C runtime and the compiler pipeline

- `src/toolchain/crates/` pipeline: tree-sitter parse (`osprey-syntax`, grammar `src/toolchain/tree-sitter-osprey/`) → AST (`osprey-ast`) → HM inference (`osprey-types`) → LLVM IR (`osprey-codegen`) → CLI (`osprey-cli`, `osprey` binary); `osprey-runtime-sys` links the C runtime
- `src/toolchain/compiler/runtime/`: pure-C runtime (fibers, HTTP/WebSocket, system ops); hardened (`-D_FORTIFY_SOURCE=2`, `-fstack-protector-strong`), warnings = errors. Perf-critical code stays C
- The root Cargo workspace is `src/toolchain/Cargo.toml`: run `cd src/toolchain && cargo ...` or pass `--manifest-path`; artifacts stay in root `target/`
- ❌ `panic!`/`unwrap()` outside quarantine → `Result` + match. Run `make ci` often; let clippy auto-fix
- Every `pub` item stays reachable or becomes `pub(crate)` so `dead_code` sees it ([LINTS-DEADCODE-REACH])
- **Silent failures:** in the Rust/C compiler and runtime → commented panic as quarantine, never surfacing in Osprey. Add a failing test; report it
- Language change → same pipeline, plus a regression in `src/osprey/tests/regressions/` and a rejection in `src/osprey/examples/failscompilation/`
- **Memory:** pluggable; GC and ARC implemented. Compile-time ownership ([the memory safety plan](../../docs/plans/memory-safety-and-compile-time-ownership.md)) will replace `none` — not in active work. ❌ build, test or bench `none`; remove it from tests/benches as you touch them
