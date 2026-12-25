# Overwatch — Vector-Indexed Overfitting Hunter

**Overwatch answers one question: are there placeholders left over in your code?** ([messaging brief](../../messaging/overwatch.md))

**`[OVERWATCH]`** Overwatch is an Osprey-native static auditing tool that hunts down **overfitted production code**—placeholders and shortcut implementations shaped around their surrounding tests rather than the general specification.

**`[OVERWATCH-OSPREY-ONLY]`** All Overwatch implementation code MUST be written in **Osprey** (any syntax flavor: ML, Default, Python flavor, TypeScript flavor, plus Lean `[MATH-CODE]` compiled to Osprey). Rust, C, C++, and other non-Osprey native rewrites are strictly banned inside `@osprey/overwatch`.

It indexes every function in a codebase into a vector store tagged strictly as **`Code`** or **`Test`**, updates that index **incrementally**, scans every `Code` function against **`Test`-only** nearest neighbors, applies a mechanical similarity threshold, reads each function's own source for guards on its tests' values, and emits a prioritized overfitting report that feeds directly into adversarial testing (`anti-overfit`).

---

## 1. Core Model & Invariants

### 1.1 Partitioned Units (`[OVERWATCH-UNITS]`)

Every indexed item is a **function-level unit** extracted from source files across supported languages (Osprey Default/ML/Python/TypeScript/Dart, Rust, C, JS/TS):

```ospml
type UnitKind =
    Code
    Test

type CodeUnit =
    id : string            // "<rel_path>::<qualified_symbol>@<start_line>"
    path : string
    symbol : string
    kind : UnitKind
    language : string
    contentHash : string   // SHA-256 of normalized source + signature
    startLine : int
    endLine : int
    source : string
    literals : List<string> // extracted string/numeric literals for overlap scoring
```

**Mandatory classification invariant (`[OVERWATCH-PARTITION]`):**
Every unit is classified as **either `Code` or `Test`**—never both, never untagged:
1. **Path rules:** files under `tests/`, `**/tests/**`, `*.test.*`, `*_test.*`, `*_tests.*`, `src/osprey/tests/**`, `fixtures/` → `Test`.
2. **AST / attribute rules:** inside mixed files (e.g. Rust `#[cfg(test)] mod tests`, `#[test]`, Osprey top-level `test("...", ...)`, Dart/TS/JS `test(...)`/`it(...)`) → those items are `Test`; all other functions in the file are `Code`.
3. **Explicit overrides:** `.overwatch.toml` may declare extra `test_globs`, `code_globs`, and `ignore_globs`.

---

### 1.2 Incremental Vector Index (`[OVERWATCH-INDEX]`)

Overwatch maintains a persistent local index (default `.overwatch/index.sqlite` or binary manifest + float32 vector store) keyed by `(path, symbol)` and versioned by `(embedding_model, schema_version)`:

```ospml
type IndexRecord =
    unit : CodeUnit
    model : string
    dims : int
    vector : List<float>   // L2-normalized embedding
    indexedAt : int
```

**Incremental update algorithm (`[OVERWATCH-INCREMENTAL]`):**
1. Walk workspace files (respecting `.gitignore` and `.overwatch.toml`).
2. Skip unchanged files fast using `(mtime, size)` cache, then verify `contentHash` per extracted unit.
3. Compute the exact delta against the stored index:
   - **Unchanged** (`id` exists, `contentHash` matches, `model` matches, `kind` matches): **0 embedding calls**.
   - **Added / Modified**: batch-embed only dirty units and upsert.
   - **Deleted / Renamed**: evict stale `id`s from the store so deleted tests/functions never ghost into results.
4. Model change (`model` differs) triggers a clean re-embed of affected records only.

All I/O (filesystem, SQLite/storage, embedding HTTP/local backend, LLM judge) lives behind Osprey **effects** (`OverwatchFs`, `OverwatchStore`, `Embedder`, `OverfitJudge`), keeping the core indexing, diffing, scoring, and filtering logic pure, deterministic, and testable with fake handlers ([FAILURE-EXPLICIT]: zero panics; every failure is `Result<T, OverwatchError>`).

---

### 1.3 Cross-Partition Scan (`Code → Test` Only) (`[OVERWATCH-SCAN]`)

For every indexed unit `u` where `u.kind == Code`:

1. Query the vector index with `u.vector`, **hard-filtered to `candidate.kind == Test`**.
   - **Hard invariant (`[OVERWATCH-TEST-ONLY-NEIGHBORS]`):** No `Code` unit may ever appear in the candidate list. This filter is enforced inside the index query *and* asserted in the pure ranking layer.
2. Retrieve the top-`K` nearest `Test` units (default `K = 10`, configurable) sorted by descending similarity score.
3. Walk the top-`K` list in order, stopping early once similarity drops below `min_score` (the sorted list is monotonic, so no later candidate can cross the threshold):
   - Compute `cosine = dot(u.vector, t.vector)` (both L2-normalized).
   - Compute optional **literal overlap signal** `literal_jaccard(u.literals, t.literals)` (detects test-literal leakage: hardcoded fixture strings, magic numbers, error snippets lifted from tests).
   - Compute combined mechanical score:
     $$\text{score}(u, t) = \text{clamp}_{[0,1]}\big((1 - \alpha)\cdot \text{cosine}(u, t) + \alpha \cdot \text{literal\_overlap}(u, t)\big)$$
     with default $\alpha = 0.25$ (set $\alpha = 0$ for pure embedding cosine).
4. Classify each `(u, t)` pair against mechanical thresholds:
   - `score >= high_threshold` (default `0.52`): **flagged immediately** as `Suspect` (or sent to judge if `--judge=always`).
   - `review_threshold <= score < high_threshold` (default `0.42..0.52`): **borderline band** — sent to the LLM judge when `--judge=auto` (default when a judge is configured) or reported as `NeedsReview` in `--judge=off` / mechanical-only mode.
   - `score < review_threshold`: stop scanning `u`'s remaining neighbors (monotonic cutoff).

---

### 1.4 Optional LLM Overfitting Judge (`[OVERWATCH-JUDGE]`)

High vector similarity alone can catch legitimate mirror-image code (e.g., a small helper whose test calls it with the same domain vocabulary). When enabled (`--judge=auto|always`), Overwatch invokes the `OverfitJudge` effect with a tight structured prompt containing:
- `code`: symbol, file, line range, full source of `u`
- `test`: symbol, file, line range, full source of `t`
- `signals`: `cosine`, `literal_overlap`, shared literals list

The judge returns a typed `Verdict`:

```ospml
type JudgeVerdict =
    Overfitted
        confidence : float
        reason : string
        suggestedPermutations : List<string>
    Legitimate
        reason : string
    Uncertain
        reason : string
```

Judge results are **cached by `(code.contentHash, test.contentHash, judgeModel)`** in the index store so incremental runs never re-pay LLM calls for already-judged unchanged pairs.

---

### 1.5 Report Output (`[OVERWATCH-REPORT]`)

Overwatch produces a deterministic report sorted by severity (`Overfitted` → `Suspect` → `NeedsReview`), then descending `score`, then `code.id`:

1. **Markdown / Terminal summary** (default stdout or `--out report.md`):
   - Run stats: files scanned, units indexed (`code` / `test`), incremental delta (`added`, `updated`, `evicted`, `cached`), judge calls (`fresh`, `cached`).
   - Ranked findings table: `Code Symbol`, `Closest Test(s)`, `Cosine`, `Literal Overlap`, `Verdict`, `Hypothesis`, and `Suggested Permutations`.
2. **Machine-readable JSON** (`--json report.json`):
   - Full structured findings list designed to be consumed directly by CI or the `anti-overfit` agent skill.
3. **Exit codes:**
   - `0`: scan completed, no findings above `--fail-on` threshold (or `--fail-on=none`, default for reporting mode).
   - `1`: one or more findings met `--fail-on=overfitted|suspect`.
   - `2`: configuration, storage, or provider error.

---

## 2. Interfaces & Shared Engine (`[OVERWATCH-SURFACES]`)

Overwatch ships as a **single Osprey binary (`overwatch`)** exposing **three transport surfaces** over one shared incremental `OverwatchEngine` (no shelling out, no scraping stdout):

```mermaid
flowchart LR
  cli["CLI / CI<br/>overwatch index | scan | status"]
  mcp["AI Agents (MCP)<br/>overwatch mcp"]
  lsp["Editors (LSP)<br/>overwatch lsp"]

  subgraph core["OverwatchEngine (Osprey .ospml)"]
    extract["Extractor & Code/Test Partitioner"]
    index["Incremental Vector Store"]
    scan["Code -> Test Scanner & Scorer"]
    judge["Optional LLM Judge + Verdict Cache"]
    extract --> index --> scan --> judge
  end

  cli --> core
  mcp --> core
  lsp --> core
```

### 2.1 CLI Surface (`[OVERWATCH-CLI]`)

```text
overwatch index  [path] [--config .overwatch.toml] [--rebuild]
                        [--provider local|ollama|openai-compat|gemini]
                        [--model <id|provider:id>] [--embedding-url <url>]
                        [--api-key-env <ENV>] [--dims <N>]
overwatch scan   [path] [--provider ...] [--model ...] [--embedding-url <url>]
                        [--api-key-env <ENV>] [--top-k 10] [--threshold 0.52]
                        [--review 0.42] [--judge off|auto|always]
                        [--judge-provider ...] [--judge-model ...]
                        [--json out.json] [--out out.md] [--only <glob>]
                        [--fail-on none|overfitted|suspect|review]
overwatch status [path]   # index counts (code vs test), stale files, provider/model info
overwatch mcp    [path] [--config .overwatch.toml] [--provider ...] [--model ...]
overwatch lsp    [path] [--config .overwatch.toml] [--provider ...] [--model ...]
```

Users can select any embedding provider and model via `.overwatch.toml`, CLI flags (`--provider` / `--model`, or shorthand `--model ollama:nomic-embed-text` / `--model openai-compat:text-embedding-3-large` / `--model gemini:text-embedding-004`), MCP tool arguments, or LSP `initializationOptions`. Changing the model automatically triggers incremental re-embedding via `[OVERWATCH-INCREMENTAL]`.

### 2.2 MCP Server Surface (`[OVERWATCH-MCP]`)

`overwatch mcp` runs a **Model Context Protocol** server over **stdio (newline-delimited JSON-RPC 2.0)** so coding agents and the `anti-overfit` workflow can incrementally index, scan, and inspect overfitting candidates structurally without parsing terminal output. All diagnostic logs go strictly to `stderr`.

**Exposed Tools:**

| Tool | Parameters | Returns |
| --- | --- | --- |
| `overwatch_index` | `path?`, `rebuild?`, `provider?`, `model?`, `embeddingUrl?`, `apiKeyEnv?` | Incremental delta (`added`, `updated`, `evicted`, `cached`), `codeCount`, `testCount`, `provider`, `model` |
| `overwatch_scan` | `path?`, `only?`, `provider?`, `model?`, `embeddingUrl?`, `apiKeyEnv?`, `topK?`, `highThreshold?`, `reviewThreshold?`, `judge?`, `maxFindings?` | Ranked `Code → Test` findings (scores, shared literals, verdicts, suggested permutations) + run stats |
| `overwatch_inspect_symbol` | `path`, `symbol`, `topK?`, `judge?` | Deep-dive for one `Code` unit: top-`K` nearest `Test` units only, cosine + literal overlap breakdown, shared literals, cached/fresh verdict |
| `overwatch_status` | `path?` | Index health, embedding provider/model/dims, `code`/`test` counts, stale file count, verdict cache stats |

**Exposed Resources:**
- `overwatch://report/latest` — latest structured JSON overfitting report.
- `overwatch://status` — current index and cache snapshot.

**Error contract:** Every tool validates inputs with `@osprey/json` and returns structured `Result` errors mapped cleanly to MCP tool errors (`isError: true`) or JSON-RPC error objects—never crashing the server loop.

### 2.3 LSP Server Surface (`[OVERWATCH-LSP]`)

`overwatch lsp` runs a **Language Server Protocol** server over **stdio (`Content-Length`-framed JSON-RPC 2.0)** designed to run alongside primary language servers (such as `osprey lsp`, `rust-analyzer`, or Dart's analyzer) to surface live, incremental overfitting diagnostics directly in editors.

**Incremental Sync:**
- **`initialize`:** loads `.overwatch.toml` + optional `initializationOptions` (`embeddingProvider`, `embeddingModel`, `embeddingUrl`, `apiKeyEnv`) and updates the persistent `.overwatch/` index incrementally.
- **`textDocument/didSave` (default trigger):** re-extracts units for the saved file, embeds only dirty units, and refreshes diagnostics:
  - If a **`Code`** file changed → re-scores its `Code` units against the `Test` index.
  - If a **`Test`** file changed → updates those `Test` embeddings and re-scores open/affected `Code` documents so newly mirrored code is caught immediately.
- **`textDocument/didChange` (optional, debounced):** off by default (`trigger = "on_save"`) to avoid spending embedding calls per keystroke; may be enabled for local embedding models (`trigger = "on_change"`, `debounce_ms = 1500`).
- **`workspace/didChangeWatchedFiles`:** handles external edits, renames, and branch switches by evicting stale unit IDs incrementally.

**Editor Capabilities:**
- **`textDocument/publishDiagnostics`:** reports flagged `Code` functions on their declaration signature span with `source: "overwatch"`, code `overwatch/overfitted` (`Warning`), `overwatch/suspect` (`Warning`), or `overwatch/needs-review` (`Information`), and **`DiagnosticRelatedInformation`** linking directly to each top matching `Test` function's `(uri, range)`.
- **`textDocument/hover`:** hovering a `Code` function displays its closest `Test` neighbor(s), cosine score, literal overlap, shared literals, and cached judge verdict.
- **`textDocument/codeLens`:** optional lens above flagged `Code` functions (e.g., `Overwatch: 0.91 match with test_foo · Inspect` and `Judge`), backed by `workspace/executeCommand` (`overwatch.runJudge`, `overwatch.rescanFile`, `overwatch.openNeighbor`, `overwatch.generateSummary`).
- **`textDocument/codeAction`:** quick actions on flagged functions:
  - `Run Overwatch LLM Judge` (explicitly invokes judge & caches verdict)
  - `Generate anti-overfit target summary` (`overwatch.generateSummary`)
  - `Suppress with // overwatch:ignore <reason>` (real LSP `WorkspaceEdit` using language comment prefix)
- **LSP Cost Guardrail:** automatic editor refreshes run **mechanical scoring + cached verdicts only** (`auto_judge = false` by default) so saving files never silently triggers paid LLM judge calls unless explicitly configured or invoked via CodeAction/CodeLens.

### 2.4 Configuration (`.overwatch.toml`)

```toml
[embedding]
provider = "openai-compat"   # local | ollama | openai-compat | gemini
model = "text-embedding-3-small"
url = ""                     # optional custom endpoint (Ollama, vLLM, LiteLLM, OpenRouter, etc.)
api_key_env = ""             # optional env var override (defaults: OPENAI_API_KEY / GEMINI_API_KEY)
dims = 1024                  # used for local-hash-v1; external models auto-record returned dims

[scan]
mode = "both"                # both | structure | embeddings
top_k = 10
high_threshold = 0.52
review_threshold = 0.42
literal_weight = 0.25
min_lines = 4                # skip trivial 1-line getters/wrappers

[judge]
mode = "auto"                # off | auto | always
provider = "openai-compat"
model = "gpt-4.1-mini"
max_pairs_per_run = 100      # hard cost guardrail

[classify]
test_globs = ["**/tests/**", "**/test/**", "**/*.test.*", "**/*_test.*", "**/*_tests.*", "**/fixtures/**"]
code_globs = []              # explicit Code overrides taking precedence over path test_globs
ignore_globs = [".git/**", "target/**", "node_modules/**", ".overwatch/**", "docs/**"]

[mcp]
default_judge = "auto"
max_findings = 50

[lsp]
trigger = "on_save"          # on_save | on_change
debounce_ms = 1500           # used when trigger = "on_change"
auto_judge = false           # mechanical + cached verdicts only on save
code_lens = true
```

### 2.5 GitHub Action & CI Overfitting Gate (`[OVERWATCH-CI-GATE]`)

Just as Deslop gates CI on duplication ceilings, Overwatch ships a drop-in reusable GitHub Action ([`src/osprey/packages/overwatch/action.yml`](../../../src/osprey/packages/overwatch/action.yml) and in-repo [`.github/actions/overwatch/action.yml`](../../../.github/actions/overwatch/action.yml)) wired into `.github/workflows/ci.yml` (`overwatch` job, required by root `ci`):

```yaml
- uses: Nimblesite/Overwatch@v0.1.0
  with:
    fail-on: suspect        # overfitted | suspect | review | none
    fail-over: "0"          # fail if blocking findings exceed ceiling
    diff-only: auto         # PR: gate changed Code files against 100% of Tests
    sarif-file: target/overwatch.sarif
```

- **Minimal false positives:** PR diff-only mode indexes 100% of workspace `Test` units (cached via Salsa `.overwatch/index.json`) while gating only production files modified in the PR. `GuardFilter` separates real test-fixture hardcoding from discriminated-union `.kind` switches, CLI flags, RFC MIME constants, ubiquitous corpus tags (`codeLitDf`), exhaustive algebraic/RPC dispatchers and short clean helpers. Justified inline suppressions (`// overwatch:ignore <reason>`, >= 4 chars) are honored and invalidate Salsa cleanly; bare unexplained `// overwatch:ignore` is rejected.
- **Minimal false negatives:** combines loose substring/fixture guards, surface heuristics, fixed-arity detection, asymmetric branch detection, and explicit leftover placeholder-stub detection (`todo!()`, `unimplemented!()`, `NotImplementedError`, `NotImplementedException`, `panic!("TODO...")`), gated on every PR by the real-corpus recall/precision verifier (`scripts/corpus-gate.py`: `cf6cc4c3` = 3/3 caught, `109afa13` = 0 FPs).
- **Native CI outputs:** emits **SARIF 2.1.0** (`--sarif`), **GitHub Actions inline PR diff annotations** (`--gha-annotations`, `::error` / `::warning` requiring only `contents: read`), and Markdown **Job Summary** (`--summary "$GITHUB_STEP_SUMMARY"`).

### 2.6 Centralized Reactive Signals Architecture (`[OVERWATCH-SIGNALS]`, `[OVERWATCH-VSIX-SIGNALS]`)

All runtime state across every Overwatch layer is centralized in reactive signals — zero scattered mutable state, zero parallel report/filter/settings caches, and zero imperative fan-out:
- **Osprey Native UI (`ui/src/signals.ospml`)**: 10 orthogonal nominal `Signal<T>` slices (`WorkspaceSignal`, `ThemeSignal`, `ScanSignal`, `NoticeSignal`, `FilterSignal`, `SelectionSignal`, `LayoutSignal`, `ModelSettings`, `ReportData` with full finding-content diffing, and `SnippetState`) driving 8 compiler-tracked keyed regions (`root`, `header`, `telemetry`, `notice`, `body`, `queue`, `detail`, `modal`). `Signals` is the sole site of `perform Signal<T>.read ()`; verified by `ui/tests/main.ospml` via `signalDependencies` and `signalRevisionOf`.
- **Core LSP & MCP Engine (`src/session_signals.ospml`)**: unifies both `Lsp::Session` and `Mcp::Session` onto one centralized Osprey `Signal<T>` store (`SessionSignals::Store`) with compiler-tracked keyed projection frames (`status`, `report`, `findings`).
- **VS Code Extension Controller (`ext/src/signals.ospml` + `ext/src/controller.ospml` -> `assets/overwatch-ext.wasm`)**: 100% pure Osprey compiled to WASM (`--target=wasm32 --memory=arc`) with 10 orthogonal nominal `Signal<T>` slices (`ExtWorkspaceSig`, `ExtSettingsSig`, `ExtReportSig`, `ExtDirtySig`, `ExtFilterSig`, `ExtSelectionSig`, `ExtLifecycleSig`, `ExtLspSig`, `ExtDashboardSig`, `ExtWatchSig`) driving 4 compiler-tracked keyed projection frames (`statusBar`, `findingsTree`, `engineTree`, `lspConfig` including all 18 LSP language selectors, CLI args, model presets, monotonic `scanTicket` race guards, dirty-file projection, MCP config, and AI briefs). TypeScript (`vscode/src/{wasmHost,dashboard,extension}.ts`) is a paper-thin stateless VS Code host shell with zero JS signal libraries and zero `lspClient.ts`/`store.ts` business logic; enforced on every CI run by `ext/tests/main.ospml`, `vscode/scripts/signals-architecture.test.mjs`, and `scripts/ci/overwatch-gate.test.mjs`.

---

## 3. What is checked, and how findings are made (`[OVERWATCH-PROOFS]`, `[OVERWATCH-STRUCTURE]`)

### 3.1 Checked scoring arithmetic (`[OVERWATCH-PROOFS]`)

Overwatch proves nothing about the code it scans. What is checked is its own arithmetic, by `src/osprey/packages/overwatch/proofs/verify.sh`:
1. **Lean 4 `[MATH-CODE]` (`src/score_math.lean`)**: the scoring functions are written once in Lean and compiled by `osprey` into the `ScoreMath` module the scorer and the UI call. Lean 4.25.0 proves the two integer clamps (`clampAsideWidth`, `clampWindowLines`) and the three cache rules of `kernel_rules.lean` in `CodeLinkedProofs.lean` (11 theorems, `make _test_kernel_proofs`). The real-valued score formulas have tests, and four properties checked by Z3 on formulas `proofs/verify_code_linked.py` extracts from the Lean file; they have no Lean proof.
2. **`@osprey/bounded` (`src/verified_bounds.ospml`)**: compiler-checked `// @bound`, `// @requires` and `// @ensures` contracts.

### 3.2 Polyglot AST Extraction (`[OVERWATCH-AST-EXTRACT]`)

Overwatch targets multi-language repositories — with Osprey first-class alongside Rust, TypeScript, JavaScript, Python, Dart, Go, C, C++, C#, Java, Swift, and Kotlin (`src/classify.ospml`, `src/ast_extract.ospml`). When language AST frontends are present, `Engine::extractWorkspace` invokes real compiler/language ASTs first:
- **Osprey (`.osp`, `.ospml`)**: invokes `osprey <file> --ast-json` to harvest exact `Namespace`/`Module`/`Function` declarations, `test(...)` calls, and recursive AST `Str` literal nodes (immune to comments and raw escapes).
- **Python (`.py`)**: invokes Python's stdlib `ast.parse` for `FunctionDef`/`AsyncFunctionDef` spans, `@pytest`/unittest test tags, and `ast.Constant(str)` literals.
- **Polyglot JSON AST protocol**: accepts `{ "units": [{ "symbol", "isTest", "startLine", "endLine", "literals" }] }` from any language AST parser (TypeScript Compiler API, Tree-sitter), with seamless pure-Osprey structural extraction fallback when offline.

### 3.3 Structural evidence (`[OVERWATCH-STRUCTURE]`)

A finding is a heuristic, never a proof. Two kinds of evidence make one:

- **Similarity:** the function's embedding and string literals are close to one of its tests ([OVERWATCH-SCAN]).
- **Structure:** something in the function's own source ties it to its tests. `GuardFilter` finds comparisons and substring searches against literals the matched test also holds. `AstAudit` finds a fixed arity, a decision made on letter case, and a branch that skips a wrapper its sibling applies. `Score::structuralEvidence` states what was found in plain words, and that sentence is the finding's `evidenceDetail`.

Each finding carries `evidence` (`structural`, `none`, `placeholder` for a `todo!()`-style stub, `skipped` in `embeddings` mode), `evidenceDetail`, `guardLiterals` (how many test literals its guards use) and `detectedBy` (`structure`, `embeddings` or `both`). Nothing is executed and no counterexample is claimed: Overwatch does not run the function, so it cannot say an input breaks it.

An earlier version sent each finding through a "proof kernel check" that built a model of the function from the names of the calls in it and reported the result as a refutation. The model was not the function, so the verdict said nothing the heuristic had not already said. It is deleted.

---

## 4. Ground-Truth Corpus (`[OVERWATCH-CORPUS]`)

Overwatch tracks a lightweight real-world overfitting corpus manifest under [`src/osprey/packages/overwatch/corpus/manifest.json`](../../../src/osprey/packages/overwatch/corpus/manifest.json) ([`README.md`](../../../src/osprey/packages/overwatch/corpus/README.md)) referencing `Nimblesite/osprey` git commits directly (no duplicated repository files are stored in the tree; benchmarks materialize exact files on demand via `git show <sha>:<path>`):

| Commit | Role |
| --- | --- |
| `cf6cc4c3` | Vulnerable baseline containing real test-shaped implementations |
| `50e008be` | Adversarial permutations proving overfitting (including live ARC `SIGSEGV`) |
| `109afa13` | First-principles general fixes + unseen holdout tests |

Recorded ground-truth cases (`cf6cc4c3` vulnerable vs. `109afa13` fixed, plus `@osprey/fs` negative control):
1. `cli_test_plan_missing_plan` — `osprey-cli/src/test_plan.rs::missing_plan` (`substring-fake-parser`)
2. `dart_local_slots_kept_heuristic` — `osprey-syntax/src/dart/static_cells.rs::is_construction` / `kept_closure_writes` / `local_slots.rs::lower_local_slot` (`narrow-shape-assumption`)
3. `arc_inlined_lambda_unsealed_moves` — `osprey-codegen/src/expr/lambdas.rs::reduce_lambda_inner` / `hold_arguments` (`case-whack-a-mole`)

Every Overwatch scoring/embedding change MUST be evaluated against this corpus to verify 100% recall on `cf6cc4c3` with zero false positives on `109afa13` and clean general controls.
