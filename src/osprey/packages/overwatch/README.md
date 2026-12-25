# Overwatch (`@osprey/overwatch`)

**Overwatch answers one question: are there placeholders left over in your code?**

It finds code shaped around its tests instead of the real problem — across the languages your repo uses ([`src/classify.ospml`](src/classify.ospml)), from your editor, desktop app, CLI, MCP server, or CI — using incremental Code→Test vector embeddings, exact AST literal-set overlap, and a companion LLM judge ([messaging brief](../../../../docs/messaging/overwatch.md), [spec](../../../../docs/specs/tooling/Overwatch.md), `[OVERWATCH]`).

Overwatch reads real ASTs where available (`osprey --ast-json`, Python stdlib `ast`, polyglot AST JSON, with built-in fallback), tags every unit strictly as `Code` or `Test`, updates its vector store incrementally with your chosen embedding model, compares `Code` functions strictly against `Test`-only neighbors, pairs candidate review with the embedding provider's companion LLM judge (zero function-name string searching per `[NO-NAME-SEARCH-OVERFIT]`), and ships **CLI**, **MCP**, **LSP**, **VS Code VSIX (Osprey Native WASM)**, and **Native Desktop (macOS Swift / Windows WinUI 3 / Linux native)** from one shared Osprey codebase.

## Usage

```bash
# Build native CLI/MCP/LSP binary (ARC memory manager)
osprey src/osprey/packages/overwatch --compile --memory=arc -o target/overwatch

# CLI (default offline local embedder, or pick any embedding provider & model)
./target/overwatch index  <path> [--rebuild] [--provider local|ollama|openai-compat|gemini] [--model <id|provider:id>]
./target/overwatch scan   <path> [--rebuild] [--changed <file>] [--model ollama:nomic-embed-text] [--embedding-url http://127.0.0.1:11434] [--top-k 10] [--threshold 0.52] [--review 0.42] [--format json|markdown] [--json out.json] [--out out.md] [--fail-on none|overfitted|suspect|review]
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

## Checked math

`src/score_math.lean` is compiled into Overwatch by `osprey math`. Its two integer clamps are proved in [`ScoreMathProofs.lean`](../../../toolchain/benchmarks/proof/overwatch/ScoreMathProofs.lean), which imports the shipped file and which CI checks (`make _test_overwatch_proofs`); every function in it computes the same bits in Lean and in Osprey (`make _test_math_oracle`). The detector, the extraction and the index are tested, not proved.

**Companion LLM Judge (`src/judge.ospml`)**: strictly bans searching source text for function call names (`[NO-NAME-SEARCH-OVERFIT]`) and pairs vector-search candidates with the configured embedding provider's companion LLM judge (`gemini` → `gemini-2.5-flash`, `ollama` → `qwen2.5-coder:7b`, `openai-compat` → `gpt-4.1-mini`) so judge-cleared `Legitimate` functions never block CI.

## Desktop & VS Code VSIX

One shared Osprey Native UI (`ui/`) compiles unchanged to both outputs, watching workspace files live via Salsa incremental AST deltas (no manual `Rescan` button):

- **VS Code VSIX (`src/toolchain/overwatch-vscode/`)**: compiles `ui/` to `overwatch-ui.wasm` (`--target=wasm32 --memory=arc`), bundles the ARC `overwatch` binary for live scanning + `overwatch lsp`, and packages `target/overwatch-vscode/overwatch-0.1.0.vsix`:
  ```bash
  npm --prefix src/toolchain/overwatch-vscode run build
  npm --prefix src/toolchain/overwatch-vscode run package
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
