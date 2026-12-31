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

# Tests

- 🚨 [What makes a proof real](../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)
- 🎬 E2E tests of real use cases. ❌ Unit tests unless isolation is needed
- 🏋 Many input permutations, user interactions and assertions per test
- ➕ Expand existing tests and examples, ❌ new files. Mix many constructs per program
- 💯 Aim for full coverage of each package and project. `coverage-thresholds.json` only goes up
- 🧬 [Mutation score](../../docs/specs/tooling/ProofGuard.md#mutation-score-per-project-mutation-score) for every project. MutantKit's run of the tests is the CI run: ❌ run them twice
- 🏃 `run_test_corpus.sh` runs `src/osprey/tests/` under GC, ARC, [ownership](../../docs/specs/compiler/0018-MemoryManagement.md) and wasm32: output = `.expectedoutput`, byte for byte. ML twins share the golden
- 🔑 Ownership: passes and is in `OWNERSHIP_ACCEPTED.txt`, or is refused by name (`make _corpus_lists` names a missing line in any of the lists)
- 🟥 `failscompilation/` must be rejected; only the editor hides it. Every other tracked program compiles in CI ([CI-PROGRAMS-COMPILE]), and Osprey code in Markdown has no warning, or names it: ` ```osprey warns=unused-private ` ([CI-SNIPPETS-LINT])
