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

- 🗺 [Pipeline, runtime and its build flags](../../src/toolchain/compiler/CLAUDE.md). Perf-critical code stays C
- 🛑 ❌ `panic!`/`unwrap()` outside quarantine: `Result` + match
- 🔇 Silent failure → commented panic as quarantine, never surfacing in Osprey, a failing test, then the fix
- 🧹 Run `make ci` often; let clippy auto-fix
- 👁 Every `pub` item is reachable or `pub(crate)` ([LINTS-DEADCODE-REACH])
- 🧬 Language change → whole pipeline, a regression in `src/osprey/tests/regressions/`, a rejection in `failscompilation/`
- 🧠 Memory = GC and ARC. ❌ Build, test or bench `none`; remove it where you touch it ([its replacement](../../docs/plans/safety/memory-safety-and-compile-time-ownership.md))
