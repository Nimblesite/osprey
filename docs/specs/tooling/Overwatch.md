# Overwatch — Vector-Indexed Overfitting Hunter

**`[OVERWATCH]`** Overwatch is an Osprey-native static + semantic auditing tool that hunts down **overfitted production code**—implementations shaped around their surrounding tests rather than the general specification.

It indexes every function in a codebase into a vector store tagged strictly as **`Code`** or **`Test`**, updates that index **incrementally**, scans every `Code` function against **`Test`-only** nearest neighbors, applies a mechanical similarity threshold (and an optional LLM judge), and emits a prioritized overfitting report that feeds directly into adversarial testing (`anti-overfit`).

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
     with default $\alpha = 0.15$ (set $\alpha = 0$ for pure embedding cosine).
4. Classify each `(u, t)` pair against mechanical thresholds:
   - `score >= high_threshold` (default `0.88`): **flagged immediately** as `OverfitCandidate` (or sent to judge if `--judge=always`).
   - `review_threshold <= score < high_threshold` (default `0.78..0.88`): **borderline band** — sent to the LLM judge when `--judge=auto` (default when a judge is configured) or reported as `NeedsReview` in `--no-llm` / mechanical-only mode.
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
- **`textDocument/codeLens`:** optional lens above flagged `Code` functions (e.g., `Overwatch: 0.91 similarity with test_foo · Inspect · Judge`), backed by `workspace/executeCommand` (`overwatch.runJudge`, `overwatch.rescanFile`, `overwatch.openNeighbor`).
- **`textDocument/codeAction`:** quick actions on flagged functions:
  - `Run Overwatch LLM Judge` (explicitly invokes judge & caches verdict)
  - `Generate anti-overfit target summary`
  - `Suppress with // overwatch:ignore <reason>`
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

---

## 3. Formal Verification Scope (`[OVERWATCH-PROOFS]`)

Per `AGENTS.md` (`[MATH-CODE]`, `[PROOF-COVERAGE-RATCHET]`), every pure mathematical and invariant-bearing core in Overwatch is written in native `.ospml` and formally verified in Lean + replayed by Osprey's proof kernel:
1. **Partition soundness:** `filterTests` never returns a `Code` unit; every neighbor in `scanResults` satisfies `neighbor.kind == Test`.
2. **Monotonic early-stop soundness:** given a similarity-sorted neighbor list, stopping at the first element `< review_threshold` misses zero elements `>= review_threshold`.
3. **Scoring bounds:** normalized cosine + weighted literal overlap stays in `[0.0, 1.0]` and is monotonic in both inputs.
4. **Incremental diff soundness:** applying `(upserts, evictions)` to the stored index produces the exact same key-set and content hashes as a full from-scratch index.
5. **Cross-surface determinism:** CLI, MCP, and LSP all invoke the same pure `scan` / `rank` pipeline, so for identical index state and parameters, all three surfaces emit identical finding order, scores, and `Test`-only neighbor lists.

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
