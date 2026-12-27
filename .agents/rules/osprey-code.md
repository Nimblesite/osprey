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

🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Writing Osprey

- 🛑 **Osprey never panics, aborts or exits.** Every failure is `Result<T, E>` or a handled effect ([FAILURE-EXPLICIT]), everywhere: language, stdlib, `src/osprey/packages/`, examples, tests, generated code. ❌ panicking builtins/prelude/runtime entry points, ❌ `extern` to `abort`/`exit`/`osprey_*_panic`, ❌ fake zero/empty values for errors. Silent failures → typed error. Removing a panic is always in scope
- Immutable types, expressions over statements, effects for abstraction, ML-style minimal brackets. Best function = one pure expression. One interpolated print, ❌ consecutive prints
- **Redundant type annotations are defects** (Hindley-Milner — leave off anything inferable):
  - `fn add(a, b) = a + b`, not `fn add(a: int, b: int)`; `|x| => x * 2`, not `|x: int| => ...`
  - ✅ annotate only the uninferable: context-free empty literal (`let xs: List<int> = []`), `extern`/ambiguous return, unconstrained type variable. Annotation never turns `Result<T, E>` into `T` — use `match` or `?:`
  - Still compiles with identical output without it → remove it. Applies to every `.osp` you touch, incl. `src/toolchain/benchmarks/`, docs, website snippets

```ospml
    // ❌ inferable signature — omit it
    escape : string -> string
    escape s = escapeControls (replace s "\"" "\\\"" ?: "") 1
```

- **Formulas are correct by construction ([CORRECT-BY-CONSTRUCTION]).** Generate the shipped Osprey from the proven Lean definition (`osprey math`) wherever its fragment reaches. Where it does not, write the formula in native Osprey (`.ospml`) and prove the IR that the compiler emits for it (IR to Lean): the definition in the theorem is translated from that IR on every run, and the theorem fails on a relevant source mutation. It proves that IR only. A theorem about a hand-written copy of the formula is a model and proves nothing. Record any notation that reads worse than the equivalent Lean in the language spec and implementation plan. Cite the original formula and pinned Mathlib declaration where applicable. [Formula and proof contract](../../docs/specs/tooling/MathToCode.md)
- **JSON and database access stay at the edges** — decode into typed records in one boundary module (via `@osprey/json`'s `Doc`) or behind an effect; ❌ `Json` values, `JsonInt`/`jsonIndex` matching or SQL in business logic
- 🐍 Python flavor scripts start with `# osprey: flavor=python` and run with **`osprey`**; their math goes in Lean ([MATH-CODE])
