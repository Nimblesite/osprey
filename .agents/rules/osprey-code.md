---
trigger: glob
description: "Writing Osprey"
globs: "**/*.osp, **/*.ospml, **/*.py, src/osprey/**"
paths:
  - "**/*.osp"
  - "**/*.ospml"
  - "**/*.py"
  - "src/osprey/**"
---

# Writing Osprey

- 🚨 [What makes a proof real](../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)
- 🛑 No panics anywhere, tests and generated code included ([FAILURE-EXPLICIT]): ❌ panicking builtins, prelude or runtime entry points, ❌ `extern` to `abort`/`exit`/`osprey_*_panic`. Removing one is always in scope
- 🎭 ❌ Fake zero or empty values. Silent failure → typed error
- 🧊 Immutable types, expressions over statements, effects for abstraction, few brackets. Best function = one pure expression
- 🚪 JSON and database access stay at the edges: typed records from one boundary module (`Doc` of `@osprey/json`), or an effect. ❌ `Json` values, `JsonInt`/`jsonIndex` or SQL in business logic
- 🏭 [Formulas](../../docs/specs/tooling/MathToCode.md): generate from proven Lean (`osprey math`). Out of its reach → native `.ospml`, and prove its emitted IR, with a source mutation that breaks the proof. ❌ Theorems about a hand-written copy
- 📚 Cite the original formula and pinned Mathlib declaration. Reads worse than Lean → record it in the spec and plan
