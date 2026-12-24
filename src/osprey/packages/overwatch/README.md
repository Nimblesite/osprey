# Overwatch (`@osprey/overwatch`)

**Overwatch answers one question: are there placeholders left over in your code?**

It finds code shaped around its tests instead of the real problem — across Osprey and 12 other languages, from your editor, desktop app, CLI, MCP server, or CI — and checks every finding with Osprey's proof kernel ([messaging brief](../../../../docs/messaging/overwatch.md), [spec](../../../../docs/specs/tooling/Overwatch.md), `[OVERWATCH]`).

Overwatch reads real ASTs where available (`osprey --ast-json`, Python stdlib `ast`, polyglot AST JSON, with built-in fallback), tags every unit strictly as `Code` or `Test`, updates its vector store incrementally with your chosen embedding model, compares `Code` functions strictly against `Test`-only neighbors, checks counterexamples inside the Osprey Proof Kernel, and ships **CLI**, **MCP**, **LSP**, **VS Code VSIX (Osprey Native WASM)**, and **Native Desktop (macOS Swift / Windows WinUI 3 / Linux native)** from one shared Osprey codebase.

## Usage

```bash
# Build native CLI/MCP/LSP binary (ARC memory manager)
osprey src/osprey/packages/overwatch --compile --memory=arc -o target/overwatch

# CLI (default offline local embedder, or pick any embedding provider & model)
./target/overwatch index  <path> [--rebuild] [--provider local|ollama|openai-compat|gemini] [--model <id|provider:id>]
./target/overwatch scan   <path> [--changed <file>] [--model ollama:nomic-embed-text] [--embedding-url http://127.0.0.1:11434] [--top-k 10] [--threshold 0.52] [--review 0.42] [--format json|markdown] [--json out.json] [--out out.md] [--fail-on none|overfitted|suspect|review]
./target/overwatch scan   <path> --provider openai-compat --model text-embedding-3-large --api-key-env OPENAI_API_KEY
./target/overwatch scan   <path> --model gemini:text-embedding-004
./target/overwatch status <path>

# CI Gate (SARIF 2.1.0, GitHub Actions annotations, Step Summary, PR diff scoping, Deslop-style ceiling)
./target/overwatch scan   <path> --fail-on suspect --fail-over 0 --gha-annotations --sarif target/overwatch.sarif --summary "$GITHUB_STEP_SUMMARY"

# MCP & LSP servers
./target/overwatch mcp <path> [--provider ...] [--model ...]
./target/overwatch lsp <path> [--provider ...] [--model ...]
```

## GitHub Action (CI Gate)

Gate pull requests against leftover placeholders and test-shaped code — mirroring Deslop's CI workflow with PR diff scoping, Salsa incremental caching, SARIF 2.1.0, and inline PR annotations:

```yaml
- uses: actions/checkout@v4
  with:
    fetch-depth: 0
- uses: ./.github/actions/overwatch # or Nimblesite/Overwatch@v0.1.0
  with:
    fail-on: suspect        # overfitted | suspect | review | none
    fail-over: "0"          # max allowed blocking findings
    diff-only: auto         # PR: gate changed Code files against 100% of workspace Tests
    sarif-file: target/overwatch.sarif
```

## Formal Verification

Overwatch enforces its scoring, partition, Salsa incremental memoization, Proof Kernel meta-soundness, UI, and overfitting-refutation invariants across machine-checked gates:

```bash
bash src/osprey/packages/overwatch/proofs/verify.sh
```

1. **Lean 4 `[MATH-CODE]` (`src/score_math.lean`)**: 9 production scoring, early-stop, severity banding, and UI clamping functions compiled directly by `osprey math` into bit-for-bit identical Osprey code.
2. **Z3 SMT-LIB2 Universal Proofs (`proofs/overwatch_invariants.smt2` & `proofs/kernel_meta_soundness.smt2`)**: **26 universal theorems (`unsat` QED)** — 14 Overwatch scoring/partition/UI invariants + 12 Proof Kernel & Salsa meta-soundness theorems (LCF isolation, Robinson resolution, Cousot interval arithmetic & lattice, Dijkstra `wp`, Cubical `hlevel`, SpecAudit anti-weakening & mutation killing vacuous/`Some LIMIT` specs, zero-trust Merkle cache soundness, Salsa red-green early-cutoff referential transparency, and overfitting refutation).
3. **Adversarial Mutant Falsification (`proofs/verify.sh` & `proofs/kernel_meta_soundness.smt2`)**: mutates 8 core/kernel invariants (4 Overwatch + 4 kernel/cache/spec/Salsa mutants) and confirms Z3 catches every single one with concrete `sat` counterexamples.
4. **Z3 String-Theory Witness Synthesis (`proofs/z3_overfit_witness.smt2`)**: `QF_SLIA` counterexample synthesis proving 3/3 `sat` adversarial inputs on corpus `cf6cc4c3` and 3/3 `unsat` on fixed `109afa13`.
5. **13-Paradigm Osprey Proof Kernel (`src/osprey/examples/proof/kernel/src/` + `src/kernel_check.ospml`)**: zero-trust LCF kernel (`Checked::theorem`, `Strings`, `Logic`, `Tactics`, `Datalog`, `Sat`, `Hoare`, `Temporal`, `Cubical`, `SpecAudit`, `Overfit`) verifying `impl(fixture) == spec(fixture)` and `impl(witness) != spec(witness)` live inside `overwatch scan`, plus 8 dependent-type `Checked::theorem` meta-proofs (`kernel/tests/meta_proofs.ospml`).
6. **`@osprey/bounded` Static Contracts (`src/verified_bounds.ospml`) & Provenance Audit (`proofs/trusted.json`)**: compiler-checked `// @bound`/`// @requires`/`// @ensures` contracts and `osprey verify audit` with `0` assumed obligations and `0` unverified FFI entries.

## Desktop & VS Code VSIX

One shared Osprey Native UI (`ui/`) compiles unchanged to both outputs, watching workspace files live via Salsa incremental AST deltas (no manual `Rescan` button):

- **VS Code VSIX (`vscode/`)**: compiles `ui/` to `overwatch-ui.wasm` (`--target=wasm32 --memory=arc`), bundles the ARC `overwatch` binary for live scanning + `overwatch lsp`, and packages `target/overwatch-vscode/overwatch-0.1.0.vsix`:
  ```bash
  npm --prefix src/osprey/packages/overwatch/vscode run build
  npm --prefix src/osprey/packages/overwatch/vscode run package
  ```
- **Native Desktop (`desktop/`)**: uses each platform's native Osprey host — **macOS Swift / AppKit** (`desktop/build.sh` -> `hosts/swift`), **Windows WinUI 3** (`desktop/build.ps1` -> `hosts/winui`), and **Linux native** (`desktop/build.sh`).

## Corpus & E2E Permutation Matrix

Real overfitting incidents discovered via `anti-overfit` are recorded in [`corpus/manifest.json`](corpus/manifest.json) (`cf6cc4c3` vulnerable vs. `50e008be` failing permutations vs. `109afa13` general fixes). No duplicate source files are stored in the repository; benchmarks materialize exact files on demand via `git show <sha>:<repo_path>`.

```bash
osprey test src/osprey/examples/proof/kernel/tests --memory=arc
osprey test src/osprey/packages/overwatch/tests --memory=gc
osprey test src/osprey/packages/overwatch/tests --memory=arc
python3 src/osprey/packages/overwatch/tests/e2e_matrix.py
python3 src/osprey/packages/overwatch/tests/vsix_per_lang_e2e.py
```
