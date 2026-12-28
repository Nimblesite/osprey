---
trigger: glob
description: "Tests"
globs: "src/osprey/tests/**, src/osprey/examples/**, **/tests/**, **/*.test.*, src/toolchain/crates/run_test_corpus.sh"
paths:
  - "src/osprey/tests/**"
  - "src/osprey/examples/**"
  - "**/tests/**"
  - "**/*.test.*"
  - "src/toolchain/crates/run_test_corpus.sh"
---

🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Tests

- ✅ E2E tests driving real use cases. Unit tests (in-crate) only when isolation is needed
- **Loaded tests:** many input permutations, many user interactions per test, many assertions per interaction
- `src/osprey/tests/` programs run via `src/toolchain/crates/run_test_corpus.sh` under GC, ARC, ownership and wasm32 (`OSPREY_TARGET=wasm32`). Under ownership every program either passes and is listed in `OWNERSHIP_ACCEPTED.txt`, or is refused by the checker by name; output matches sibling `.expectedoutput` byte-for-byte; ML twin shares the Default twin's golden
- `src/osprey/examples/failscompilation/` = programs the compiler must reject; the editor hides them (`osprey.diagnostics.exclude`), never the CLI. Every other tracked program compiles in CI (`make _check_programs`, [CI-PROGRAMS-COMPILE])
- Expand existing tests/examples, ❌ new files; mix many constructs per program
- 💯 coverage aim per package/project; `coverage-thresholds.json` only goes ⬆️
