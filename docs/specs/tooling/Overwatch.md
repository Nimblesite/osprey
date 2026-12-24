# Overwatch — Vector-Indexed Overfitting Hunter

**Overwatch answers one question: are there placeholders left over in your code?** ([messaging brief](../../messaging/overwatch.md))

**`[OVERWATCH]`** Overwatch is an Osprey-native static, semantic, and proof-assisted auditing tool that hunts down **overfitted production code**—placeholders and shortcut implementations shaped around their surrounding tests rather than the general specification.

**`[OVERWATCH-OSPREY-ONLY]`** All Overwatch implementation code MUST be written in **Osprey** (any syntax flavor: ML, Default, Python flavor, TypeScript flavor, plus Lean `[MATH-CODE]` compiled to Osprey). Rust, C, C++, and other non-Osprey native rewrites are strictly banned inside `@osprey/overwatch`.

It indexes every function in a codebase into a vector store tagged strictly as **`Code`** or **`Test`**, updates that index **incrementally**, scans every `Code` function against **`Test`-only** nearest neighbors, applies a mechanical similarity threshold, runs Osprey's Proof Kernel (`proof::Overfit`), and emits a prioritized overfitting report that feeds directly into adversarial testing (`anti-overfit`).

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
mode = "both"                # both | kernel | embeddings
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

- **Minimal false positives:** PR diff-only mode indexes 100% of workspace `Test` units (cached via Salsa `.overwatch/index.json`) while gating only production files modified in the PR. `GuardFilter` separates real test-fixture hardcoding from discriminated-union `.kind` switches, CLI flags, RFC MIME constants, ubiquitous corpus tags (`codeLitDf`), exhaustive algebraic/RPC dispatchers, and short clean helpers certified by the Proof Kernel. Justified inline suppressions (`// overwatch:ignore <reason>`, >= 4 chars) are honored and invalidate Salsa cleanly; bare unexplained `// overwatch:ignore` is rejected.
- **Minimal false negatives:** combines the 13-paradigm Proof Kernel, loose substring/fixture guards, surface heuristics, fixed-arity Hoare refutation, asymmetric branch detection, and explicit leftover placeholder-stub detection (`todo!()`, `unimplemented!()`, `NotImplementedError`, `NotImplementedException`, `panic!("TODO...")`), gated on every PR by the real-corpus recall/precision verifier (`scripts/corpus-gate.py`: `cf6cc4c3` = 3/3 caught, `109afa13` = 0 FPs).
- **Native CI outputs:** emits **SARIF 2.1.0** (`--sarif`), **GitHub Actions inline PR diff annotations** (`--gha-annotations`, `::error` / `::warning` requiring only `contents: read`), and Markdown **Job Summary** (`--summary "$GITHUB_STEP_SUMMARY"`).

### 2.6 Centralized Reactive Signals Architecture (`[OVERWATCH-SIGNALS]`, `[OVERWATCH-VSIX-SIGNALS]`)

All runtime state across every Overwatch layer is centralized in reactive signals — zero scattered mutable state, zero parallel report/filter/settings caches, and zero imperative fan-out:
- **Osprey Native UI (`ui/src/signals.ospml`)**: 10 orthogonal nominal `Signal<T>` slices (`WorkspaceSignal`, `ThemeSignal`, `ScanSignal`, `NoticeSignal`, `FilterSignal`, `SelectionSignal`, `LayoutSignal`, `ModelSettings`, `ReportData` with full finding-content diffing, and `SnippetState`) driving 8 compiler-tracked keyed regions (`root`, `header`, `telemetry`, `notice`, `body`, `queue`, `detail`, `modal`). `Signals` is the sole site of `perform Signal<T>.read ()`; verified by `ui/tests/main.ospml` via `signalDependencies` and `signalRevisionOf`.
- **Core LSP & MCP Engine (`src/session_signals.ospml`)**: unifies both `Lsp::Session` and `Mcp::Session` onto one centralized Osprey `Signal<T>` store (`SessionSignals::Store`) with compiler-tracked keyed projection frames (`status`, `report`, `findings`).
- **VS Code Extension Controller (`ext/src/signals.ospml` + `ext/src/controller.ospml` -> `assets/overwatch-ext.wasm`)**: 100% pure Osprey compiled to WASM (`--target=wasm32 --memory=arc`) with 10 orthogonal nominal `Signal<T>` slices (`ExtWorkspaceSig`, `ExtSettingsSig`, `ExtReportSig`, `ExtDirtySig`, `ExtFilterSig`, `ExtSelectionSig`, `ExtLifecycleSig`, `ExtLspSig`, `ExtDashboardSig`, `ExtWatchSig`) driving 4 compiler-tracked keyed projection frames (`statusBar`, `findingsTree`, `engineTree`, `lspConfig` including all 18 LSP language selectors, CLI args, model presets, monotonic `scanTicket` race guards, dirty-file projection, MCP config, and AI briefs). TypeScript (`vscode/src/{wasmHost,dashboard,extension}.ts`) is a paper-thin stateless VS Code host shell with zero JS signal libraries and zero `lspClient.ts`/`store.ts` business logic; enforced on every CI run by `ext/tests/main.ospml`, `vscode/scripts/signals-architecture.test.mjs`, and `scripts/ci/overwatch-gate.test.mjs`.

---

## 3. Formal Verification & Proof-Carrying Overfitting Detection (`[OVERWATCH-PROOFS]`, `[OVERWATCH-KERNEL-OVERFIT]`)

### 3.1 Verified Scoring & Partition Core (`[OVERWATCH-PROOFS]`)

Per `AGENTS.md` (`[MATH-CODE]`, `[PROOF-COVERAGE-RATCHET]`), every pure mathematical and invariant-bearing core in Overwatch is formally verified across six machine-checked gates (`src/osprey/packages/overwatch/proofs/verify.sh`):
1. **Lean 4 `[MATH-CODE]` (`src/score_math.lean`)**: production scoring (`clamp01`, `combinedScore`, `smellSignal`, `pairScore`, `bandCode`, `shouldEarlyStop`, `scorePermille`, `clampAsideWidth`, `clampWindowLines`) compiled directly by `osprey math` into bit-exact Osprey code shared by both `@osprey/overwatch` and `@osprey/overwatch/ui`.
2. **Z3 SMT-LIB2 Universal Proofs (`proofs/overwatch_invariants.smt2`)**: 15 universal theorems (`unsat` QED) proving `[0, 1]` closure, idempotence, cosine/literal monotonicity, severity totality, monotonic early-stop completeness, strict `Code ∩ Test = ∅` Test-only neighbor isolation, Cauchy-Schwarz candidate completeness, and UI bounds — paired with 4 adversarial mutant falsifications verifying Z3 catches weakened formulas with concrete `sat` counterexamples.
3. **`@osprey/bounded` Static Contracts (`src/verified_bounds.ospml`)**: compiler-checked `// @bound`, `// @requires`, and `// @ensures` interval & effect contracts.
4. **Provenance Audit (`proofs/trusted.json`)**: checked by `osprey verify audit` with `0` assumed obligations in user code and `0` unverified FFI entries.

### 3.2 Polyglot AST Extraction (`[OVERWATCH-AST-EXTRACT]`)

Overwatch targets multi-language repositories — with Osprey first-class alongside Rust, TypeScript, JavaScript, Python, Dart, Go, C, C++, C#, Java, Swift, and Kotlin (`src/classify.ospml`, `src/ast_extract.ospml`). When language AST frontends are present, `Engine::extractWorkspace` invokes real compiler/language ASTs first:
- **Osprey (`.osp`, `.ospml`)**: invokes `osprey <file> --ast-json` to harvest exact `Namespace`/`Module`/`Function` declarations, `test(...)` calls, and recursive AST `Str` literal nodes (immune to comments and raw escapes).
- **Python (`.py`)**: invokes Python's stdlib `ast.parse` for `FunctionDef`/`AsyncFunctionDef` spans, `@pytest`/unittest test tags, and `ast.Constant(str)` literals.
- **Polyglot JSON AST protocol**: accepts `{ "units": [{ "symbol", "isTest", "startLine", "endLine", "literals" }] }` from any language AST parser (TypeScript Compiler API, Tree-sitter), with seamless pure-Osprey structural extraction fallback when offline.

### 3.3 Multi-Paradigm Proof-Carrying Overfitting Verification (`[OVERWATCH-KERNEL-OVERFIT]`, `[PROOF-KERNEL-STRINGS]`, `[PROOF-KERNEL-LOGIC]`, `[PROOF-KERNEL-TACTICS]`, `[PROOF-KERNEL-DATALOG-EGRAPH]`, `[PROOF-KERNEL-SAT]`, `[PROOF-KERNEL-HOARE]`, `[PROOF-KERNEL-TEMPORAL]`)

Prior overfitting literature relies on dynamic test generation/fuzzing (Smith et al., ESEC/FSE 2015; Le et al., EMSE 2018) or trusted external translators without a checked kernel. Overwatch runs **one unified engine** combining vector/literal similarity, polyglot AST extraction, and a **13-paradigm Osprey Proof Kernel constellation** where *every* symbolic, relational, equational, SAT, Hoare, temporal, cubical, and tactic-based reasoning engine remains untrusted relative to one small, sound LCF dependent-type kernel (`proof::Checked`):

| Paradigm & Lineage | Module in Osprey Proof Kernel | Live Role in Overwatch & Osprey Verification |
| --- | --- | --- |
| **1. Lean 4 / Martin-Löf Dependent Type Theory** | `proof::Checked`, `proof::Inductive`, `proof::Infer`, `proof::Reduce`, `proof::Strings` (`[PROOF-KERNEL-STRINGS]`) | Small trusted computing base (`Checked::theorem` + `Inductive::declare` deriving `Bool.rec`, `Eq.rec`, `UnitKind.rec`, `Nat`, `List`, `True`, `False` with zero logic axioms) and closed `String`/`Bool`/`Nat` computational reflection. Zero new `Term` constructors. |
| **2. Coq / Rocq LCF Tactics & Tacticals** | `proof::Tactics` (`[PROOF-KERNEL-TACTICS]`) | Goal-directed proof synthesizer (`intro`, `intros`, `assumption`, `apply`, `exact`, `auto`, `seq`, `tryTac`, `orElse`, `repeat`) synthesizing de Bruijn proof terms verified exclusively through `Checked::theorem` (Milner's LCF soundness guarantee). |
| **3. Lisp / ACL2 S-Expression Rewriting** | `proof::Logic` (`rewriteRule`, `rewriteStep`, `rewriteFixpoint`) | Homoiconic Lisp S-expression AST representation (`LAtom`, `LVar`, `LList`) and pattern-directed fixpoint macro/algebraic normalization normalizing raw extracted AST observations into canonical relational facts. |
| **4. Prolog Horn-Clause SLD Resolution** | `proof::Logic` (`[PROOF-KERNEL-LOGIC]`) | Robinson unification with occurs check, alpha-renaming, relational builtins (`diff`, `eq`, `concat`, `member`), and bounded backward-chaining SLD backtracking (`queryAll`, `queryValues`) deriving symbolic overfitting diagnoses, S-expression proof traces, and candidate witnesses from extracted AST facts. |
| **5. Datalog / Soufflé Bottom-Up Fixpoint** | `proof::Datalog` (`saturate`, `queryFacts`, `[PROOF-KERNEL-DATALOG-EGRAPH]`) | Guaranteed-terminating bottom-up least Herbrand fixpoint evaluation over finite AST/call-graph relations (even on cyclic call graphs where top-down Prolog requires depth cutoffs), deriving transitive overfitting risk facts. |
| **6. `egg` / `egglog` E-Graph Equality Saturation** | `proof::Datalog` (`EGraph`, `egUnion`, `egEquivalent`, `saturateEq`) | Non-destructive equality saturation with union-find congruence closure over S-expressions. |
| **7. DPLL/CDCL SAT + LCF Resolution Refutation** | `proof::Sat` (`solve`, `verifyModel`, `verifyResolutionProof`, `[PROOF-KERNEL-SAT]`) | Proof-producing DPLL + unit propagation solver returning either an independently checked `SatModel` (on the branch-guard CNF built from `AstAudit::analyzeAsymmetricCfg`) or a lifted Robinson binary resolution refutation `SatUnsat` independently verified by a tiny LCF checker (soundness proved in Lean 4 `AlgorithmSoundness.lean`). |
| **8. Hoare Logic, Dijkstra `wp` & Cousot Interval AI** | `proof::Hoare` (`wp`, `iJoin`/`iMeet`/`iWiden`, `verifyTriple`, `[PROOF-KERNEL-HOARE]`) | Weakest-precondition verification-condition generation (`wp(S, Q)`) paired with Lean 4-verified Cousot interval abstract interpretation (`interval_math.lean`) and concrete witness execution on the actual extracted arity bound `k` from `AstAudit::analyzeFixedArity`. |
| **9. CTL / TLA+ Finite-State Kripke Model Checking** | `proof::Temporal` (`satStates`, `check`, `checkSafety`, `[PROOF-KERNEL-TEMPORAL]`) | Tarski-Knaster least/greatest fixpoint CTL evaluator (`EX`, `AX`, `EF`, `AF`, `EG`, `AG`, `EU`) + SPIN-style shortest BFS counterexample trace extractor verifying the Kripke CFG built directly from `AstAudit::analyzeAsymmetricCfg` (`entry -> else:<callee>`). |
| **10. Dependent-Type Witness Proofs & QuickChick Shrinking** | `proof::Overfit` (`proveFixtureEq`, `proveRefutesUniversal`, `proveUniversalEquiv`, `verifyWitnessBatch`) + `proof::Datalog::shrinkWitness` | Concrete `Checked::theorem` proofs bound directly to `impl`, `spec`, `fixture`, and `witness`: proves `Eq.{1} Bool (impl t) (spec t)` via `Eq.refl` for every fixture `t`, proves `(∀ x : String, Eq.{1} Bool (impl x) (spec x)) → False` via `Eq.rec` + `Bool.rec` large elimination for every witness `w` (any forged witness triggers a kernel `type mismatch`), proves `Eq.{1} UnitKind Code Test → False` via `UnitKind.rec`, and shrinks counterexamples deterministically. |
| **11. Predicative Cartesian Cubical & Controlled Unfolding** | `proof::Cubical` (`verifyPath`, `CFunext`, `CCoe`, `checkHLevel`, `[PROOF-KERNEL-CUBICAL]`) | Standalone Cartesian cubical reducer/checker alongside core Martin-Löf `Checked`: computational path boundaries (`@0`/`@1`), Kan coercion regularity (`cubical_math.lean`), axiom-free `CFunext`, homotopy truncation levels, and Gratzer-style opaque-by-default controlled unfolding. |
| **12. Mechanical Spec-Vacuity & Zero-Trust SHA-256 Merkle Proof Cache** | `proof::SpecAudit` + `proof::Sha256` (`[PROOF-KERNEL-SPEC-AUDIT]`) | Closes Rattle/AnTT's two documented failure classes: mechanically mutation-tests contracts to reject vacuous/`Some LIMIT` wildcard traps, enforces postcondition anti-weakening monotonicity, and seals cached verdicts with pure-Osprey FIPS 180-4 SHA-256 Merkle digests + `axiomCount == 0` (`kernel_rules.lean`). |
| **13. Code-Linked Lean 4.25.0 `[MATH-CODE]`, `@osprey/bounded`, Z3 & Salsa** | `kernel_proofs/*.lean` + `@osprey/bounded` + `overwatch::Salsa` (`[OVERWATCH-SALSA-INCREMENTAL]`) + `proofs/*.smt2` | **94 Lean 4.25.0 theorems** (`0` `sorryAx`, `0` custom axioms) over 5 executed `[MATH-CODE]` modules + `OverwatchProofs.lean` (partition disjointness, monotonic early-stop completeness, and exact incremental diff equivalence with full rebuild) + 8 `lean4export` theorems replayed inside Osprey's `Checked::exported`, compiler-checked `@bound`/`@requires`/`@ensures`, persistent Salsa red-green early-cutoff query memoization, and **27 Z3 universal theorems** + **8 adversarial mutant falsifications**. |

#### Zero-Trust Unified Verification Pipeline (`AstAudit` + `KernelCheck::auditWithAst`)
1. **Salsa Red-Green AST-Delta Filtering (`overwatch::Salsa`):** File edits invalidate ONLY `in:file:<changed>` -> `q:ast:<changed>`. Comment/formatting edits trigger **early cutoff** (identical AST unit hash -> 0 embeddings, 0 rescoring, 0 kernel re-runs); `Code`-only edits leave `q:test_index` green so untouched `Code` files hit O(1) cached findings.
2. **Real AST/CFG Structural Extraction (`overwatch::AstAudit` + `overwatch::GuardFilter`):** Parses actual brace/block branch structure, compact loop-free fixed-arity bounds, uppercase-only semantic heuristics, delimiter parsers, closed-set dispatch tables, and same-line concrete test fixtures directly from `CodeUnit.source`. When no structural overfitting evidence is extracted, Overwatch returns honest `kernelStatus = "unverified"` (never a fake `"certified"` verdict, because finite sampling alone cannot prove universal equivalence `∀ x, impl x = spec x` over arbitrary distinct functions).
3. **Normalize, Saturate & Derive (Lisp + Soufflé Datalog + Prolog SLD):** Extracted AST facts normalize via `Logic::rewriteFixpoint`, saturate via bottom-up `Datalog::saturate`, and derive the diagnosis, trace, and initial witness candidates via `Logic::queryAll`.
4. **Source-Extracted Formal Oracles (SAT + Hoare/Cousot + CTL/TLA+):**
   - `Temporal::checkSafety` and `Sat::solve` + `Sat::verifyModel` verify the Kripke CFG and branch CNF built directly from `AstAudit::analyzeAsymmetricCfg` (`entry -> else:<callee>`);
   - `Hoare::verifyTriple` verifies the Hoare AST parameterized by the extracted integer bound `k` from `AstAudit::analyzeFixedArity` over `[0, k + 8]`;
   - `Datalog::shrinkWitness` deterministically minimizes breaking witnesses while preserving kernel divergence.
5. **Dependent-Type Kernel TCB Gate (`proof::Overfit::verifyWitnessBatch`):** Inside `Checked::theorem` over real `Inductive::declare` families (`False`, `True`, `Bool`, `Eq`, `Nat`, `List`, `UnitKind`):
   - Proves `Eq.{1} Bool (impl t_i) (spec t_i)` via `Eq.refl` on every actual matched test fixture `t_i`;
   - Proves `(∀ x : String, Eq.{1} Bool (impl x) (spec x)) → False` via `Eq.rec` + `Bool.rec` large elimination on every separating witness `w_j`;
   - Confirms `Checked::theorem` rejects `proveUniversalEquiv` (`∀ x : String, Eq.{1} Bool (impl x) (spec x)`), and independently proves `Eq.{1} UnitKind UnitKind.code UnitKind.test → False` via `UnitKind.rec`.

### 3.4 Scholarly Foundations & References

1. **Lean 4 / Dependent-Type Kernel & Proof-Producing `bv_decide`:** L. de Moura and S. Ullrich, *"The Lean 4 Theorem Prover and Programming Language,"* CADE-28, LNCS 12699, pp. 625–635, Springer, 2021.
2. **LCF Architecture & Coq/Rocq Tactics:** M. J. C. Gordon, R. Milner, and C. P. Wadsworth, *"Edinburgh LCF,"* LNCS 78, Springer, 1979; Y. Bertot and P. Castéran, *"Interactive Theorem Proving and Program Development: Coq'Art,"* Springer, 2004.
3. **Prolog & Robinson Unification / Resolution:** J. A. Robinson, *"A Machine-Oriented Logic Based on the Resolution Principle,"* Journal of the ACM, 12(1):23–41, 1965; R. Kowalski, *"Predicate Logic as Programming Language,"* IFIP Congress, 1974.
4. **Lisp Computational Logic (ACL2):** M. Kaufmann and J S. Moore, *"An Industrial Strength Theorem Prover for a Logic Based on Common Lisp,"* IEEE Transactions on Software Engineering, 23(4):203–213, 1997.
5. **Datalog Static Program Analysis (Soufflé):** B. Scholz, H. Jordan, P. Subotić, and T. Westmann, *"On Fast Large-Scale Program Analysis in Datalog,"* CC 2016, pp. 196–206, ACM, 2016; H. Jordan, B. Scholz, and P. Subotić, *"Soufflé: On Synthesis of Program Analyzers,"* CAV 2016, LNCS 9780, pp. 422–430, Springer, 2016.
6. **Equality Saturation & Unifying Datalog with E-Graphs (`egg` / `egglog`):** M. Willsey, C. Nandi, Y. R. Wang, O. Flatt, Z. Tatlock, and P. Panchekha, *"egg: Fast and Extensible Equality Saturation,"* Proc. ACM Program. Lang. 5 (POPL 2021), Article 23, 2021; Y. Zhang, Y. R. Wang, O. Flatt, D. Cao, P. Zucker, E. Rosenthal, Z. Tatlock, and M. Willsey, *"Better Together: Unifying Datalog and Equality Saturation,"* Proc. ACM Program. Lang. 7 (PLDI 2023), Article 125, 2023.
7. **DPLL / CDCL SAT & Proof-Producing Clausal Refutation (DRAT):** M. Davis, G. Logemann, and D. Loveland, *"A Machine Program for Theorem-Proving,"* Communications of the ACM, 5(7):394–397, 1962; J. P. Marques-Silva and K. A. Sakallah, *"GRASP: A Search Algorithm for Propositional Satisfiability,"* IEEE Transactions on Computers, 48(5):506–521, 1999; M. J. H. Heule, W. A. Hunt Jr., and N. Wetzler, *"Trimming while Checking Clausal Proofs,"* FMCAD 2013, pp. 181–188, IEEE, 2013.
8. **Hoare Logic, Weakest Preconditions & Abstract Interpretation:** C. A. R. Hoare, *"An Axiomatic Basis for Computer Programming,"* Communications of the ACM, 12(10):576–580, 1969; E. W. Dijkstra, *"Guarded Commands, Nondeterminacy and Formal Derivation of Programs,"* Communications of the ACM, 18(8):453–457, 1975; P. Cousot and R. Cousot, *"Abstract Interpretation: A Unified Lattice Model for Static Analysis of Programs by Construction or Approximation of Fixpoints,"* POPL 1977, pp. 238–252, ACM, 1977.
9. **Temporal Logic Model Checking (CTL, TLA+, SPIN):** E. M. Clarke, E. A. Emerson, and A. P. Sistla, *"Automatic Verification of Finite-State Concurrent Systems Using Temporal Logic Specifications,"* ACM TOPLAS, 8(2):244–263, 1986; L. Lamport, *"The Temporal Logic of Actions,"* ACM TOPLAS, 16(3):872–923, 1994; G. J. Holzmann, *"The Model Checker SPIN,"* IEEE Transactions on Software Engineering, 23(5):279–295, 1997.
10. **Cartesian Cubical Type Theory & Controlled Unfolding:** C. Angiuli, G. Brunerie, T. Coquand, R. Harper, K.-B. Hou (Favonia), and D. R. Licata, *"Syntax and Models of Cartesian Cubical Type Theory,"* Mathematical Structures in Computer Science, 31(4):424–468, 2021; C. Cohen, T. Coquand, S. Huber, and A. Mörtberg, *"Cubical Type Theory: A Constructive Interpretation of the Univalence Axiom,"* TYPES 2015, LIPIcs 69, 2018; A. Vezzosi, A. Mörtberg, and A. Abel, *"Cubical Agda: A Dependently Typed Programming Language with Univalence and Higher Inductive Types,"* Proc. ACM Program. Lang. 3 (ICFP 2019), Article 87, 2019; D. Gratzer, J. Sterling, and L. Birkedal, *"Controlling Unfolding in Type Theory,"* 2022.
11. **Demand-Driven Incremental Computation (Salsa / Adapton / Build Systems à la Carte):** N. Matsakis et al., *"Salsa: A Generic Framework for On-Demand, Incrementalized Computation,"* 2018; M. A. Hammer, K. Y. Phang, M. Hicks, and J. S. Foster, *"Adapton: Composable, Demand-Driven Incremental Computation,"* PLDI 2014, pp. 156–166, ACM, 2014; A. Mokhov, N. Mitchell, and S. Peyton Jones, *"Build Systems à la Carte,"* Proc. ACM Program. Lang. 2 (ICFP 2018), Article 79, 2018.
12. **Counterexample Generation, Property-Based Shrinking & Small-Scope Hypothesis (Nitpick / QuickChick / Alloy):** J. C. Blanchette and T. Nipkow, *"Nitpick: A Counterexample Generator for Higher-Order Logic Based on a Relational Model Finder,"* ITP 2010, LNCS 6172, pp. 131–146, Springer, 2010; L. Lampropoulos, Z. Paraskevopoulou, and B. C. Pierce, *"Generating Good Generators for Inductive Relations (QuickChick),"* Proc. ACM Program. Lang. 2 (POPL 2018), Article 45, 2018; D. Jackson, *"Alloy: A Lightweight Object Modelling Notation,"* ACM TOSEM, 11(2):256–290, 2002 (small-scope evaluation: A. Andoni, D. Daniliuc, S. Khurshid, D. Marinov, MIT LCS 2002).
13. **Refinement Types & SMT-Backed Program Verifiers (Liquid Haskell / F* / Dafny / Why3 / Z3 LCF):** P. M. Rondon, M. Kawaguchi, and R. Jhala, *"Liquid Types,"* PLDI 2008, pp. 159–169, ACM, 2008; N. Vazou, E. L. Seidel, R. Jhala, D. Vytiniotis, and S. Peyton Jones, *"Refinement Types for Haskell,"* ICFP 2014, pp. 269–282, ACM, 2014; N. Swamy et al., *"Dependent Types and Multi-Monadic Effects in F*,"* POPL 2016, pp. 256–270, ACM, 2016; K. R. M. Leino, *"Dafny: An Automatic Program Verifier for Functional Correctness,"* LPAR-16, LNCS 6355, pp. 348–370, Springer, 2010; J.-C. Filliâtre and A. Paskevich, *"Why3 — Where Programs Meet Provers,"* ESOP 2013, LNCS 7792, pp. 125–128, Springer, 2013; S. Böhme and T. Weber, *"Fast LCF-Style Proof Reconstruction for Z3,"* ITP 2010, LNCS 6172, pp. 179–194, Springer, 2010.
14. **Dependent Pattern Coverage & Guard Trees (Agda / GHC):** J. Cockx and A. Abel, *"Elaborating Dependent (Co)pattern Matching,"* Proc. ACM Program. Lang. 2 (ICFP 2018), Article 75, 2018; S. Graf, S. Peyton Jones, and R. G. Scott, *"Lower Your Guards: A Compositional Pattern-Match Coverage Checker,"* Proc. ACM Program. Lang. 4 (ICFP 2020), Article 107, 2020.
15. **Test-Suite Overfitting & Specification Mutation Auditing:** E. K. Smith, E. T. Barr, C. Le Goues, and Y. Brun, *"Is the Cure Worse Than the Disease? Overfitting in Automated Program Repair,"* ESEC/FSE 2015, pp. 532–543, ACM, 2015; X.-B. D. Le, F. Thung, D. Lo, and C. Le Goues, *"Overfitting in Semantics-Based Automated Program Repair,"* Empirical Software Engineering, 23(5):3007–3033, 2018.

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
