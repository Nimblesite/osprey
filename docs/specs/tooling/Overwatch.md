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

## 2. CLI Surface (`[OVERWATCH-CLI]`)

```text
overwatch index [path] [--config .overwatch.toml] [--rebuild]
overwatch scan  [path] [--top-k 10] [--threshold 0.88] [--review 0.78]
                       [--judge off|auto|always] [--json out.json] [--out out.md]
                       [--only <glob>] [--fail-on none|overfitted|suspect]
overwatch status [path]   # index counts (code vs test), stale files, model info
```

Configuration in `.overwatch.toml`:
```toml
[embedding]
provider = "openai-compat"   # or "local-ollama" | "gemini"
model = "text-embedding-3-small"
batch_size = 64

[scan]
top_k = 10
high_threshold = 0.88
review_threshold = 0.78
literal_weight = 0.15
min_lines = 4                # skip trivial 1-line getters/wrappers

[judge]
mode = "auto"                # off | auto | always
provider = "openai-compat"
model = "claude-sonnet-4-6"
max_pairs_per_run = 100      # hard cost guardrail

[classify]
test_globs = ["**/tests/**", "**/*.test.*", "**/*_test.*"]
ignore_globs = ["target/**", "node_modules/**", "docs/**"]
```

---

## 3. Formal Verification Scope (`[OVERWATCH-PROOFS]`)

Per `AGENTS.md` (`[MATH-CODE]`, `[PROOF-COVERAGE-RATCHET]`), every pure mathematical and invariant-bearing core in Overwatch is written in native `.ospml` and formally verified in Lean + replayed by Osprey's proof kernel:
1. **Partition soundness:** `filterTests` never returns a `Code` unit; every neighbor in `scanResults` satisfies `neighbor.kind == Test`.
2. **Monotonic early-stop soundness:** given a similarity-sorted neighbor list, stopping at the first element `< review_threshold` misses zero elements `>= review_threshold`.
3. **Scoring bounds:** normalized cosine + weighted literal overlap stays in `[0.0, 1.0]` and is monotonic in both inputs.
4. **Incremental diff soundness:** applying `(upserts, evictions)` to the stored index produces the exact same key-set and content hashes as a full from-scratch index.
