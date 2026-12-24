# Delivery Plan: Overwatch (Vector-Indexed Overfitting Hunter)

Normative specification: [`docs/specs/tooling/Overwatch.md`](../../specs/tooling/Overwatch.md) (`[OVERWATCH]`). Messaging brief: [`docs/messaging/overwatch.md`](../../messaging/overwatch.md) — *"Overwatch answers one question: are there placeholders left over in your code?"*

**Goal:** Ship Overwatch as an Osprey-native tool (`src/osprey/packages/overwatch/`) with shared CLI, MCP, LSP, VS Code VSIX (Osprey Native WASM), and Native Desktop (Swift / WinUI 3 / Linux) surfaces over one incremental engine that indexes codebase functions into a `Code`/`Test`-partitioned vector store, scans every `Code` function against `Test`-only neighbors using mechanical similarity + Osprey Proof Kernel refutation + optional LLM judgment, and surfaces actionable overfitting findings.

**Constraints (`AGENTS.md`, `[OVERWATCH-OSPREY-ONLY]`):**
- **100% Osprey** (any syntax flavor: `.ospml`, `.osp`, Python flavor, TypeScript flavor, plus Lean `[MATH-CODE]` compiled by `osprey math`). **Rust, C, C++, etc. are strictly banned in Overwatch** (enforced automatically by `proofs/verify.sh` Gate 0).
- Zero panics (`Result<T, E>` everywhere), all `.ospml` files `< 500 LOC`.
- All I/O cleanly factored behind injectable boundaries so tests run deterministically under **GC** and **ARC (`0 live objects, 0 KiB` verified via `OSPREY_ARC_DEBUG=1`)**.
  - *Honest note on `--memory=ownership` (`[MEM-OWNERSHIP-STATIC]`):* Osprey's static single-owner mode rejects shared JSON, Signal, Map, and AST graphs—including Osprey's own JSON and Signal stdlib primitives (`jsonText`, `signalRefreshKeyed`, `__signalKeyed`, etc.)—by design (`src/toolchain/crates/corpus_files.sh`). Overwatch therefore ships and is verified on **ARC** (native AOT & WASM) and **GC**.
- Pure math/partition/diff/cutoff logic formally verified in Lean 4.25.0 + Z3 and overfitting counterexamples checked live by Osprey's dependent-type proof kernel (`proof::Strings` + `proof::Overfit` via `Inductive::declare` and `Checked::theorem`).

---

## Phase 1 — Core Types, Partitioning & Unit Extraction
- [x] **1.1 Package scaffold:** Created `src/osprey/packages/overwatch/` (`osprey.toml`, `src/types.ospml`, `src/classify.ospml`, `src/extract.ospml`, `src/ast_extract.ospml`, `src/config.ospml`).
- [x] **1.2 Strict `Code` vs `Test` classifier (`[OVERWATCH-PARTITION]`):**
  - Path/glob matcher (`tests/`, `*.test.*`, `*_test.*`, `.overwatch.toml` `test_globs`, `code_globs`, `ignore_globs` overrides).
  - Language-aware inline test detection (Osprey `test(...)`, Rust `#[cfg(test)]`/`#[test]`, Dart/TS/JS `test(...)`/`it(...)`, Python `test_*`/`@pytest`, plus full Deslop language family in `src/classify.ospml`).
- [x] **1.3 Function & literal extractor:**
  - Extracts function units `(id, symbol, path, startLine, endLine, source, contentHash, literals)` using real AST frontends first (`osprey --ast-json` for Osprey, `python3` stdlib `ast.parse` for Python, polyglot JSON AST protocol) with pure-Osprey structural fallback across all supported languages.
  - Skips trivial functions below `min_lines` and normalizes whitespace/comments for stable `contentHash`.
- [x] **Gate:** Unit & E2E tests verify 100% of extracted units have exact `Code | Test` tags with zero misclassification on mixed files (e.g., Rust files with inline `#[cfg(test)] mod tests`) and `code_globs` overrides.

## Phase 2 — Incremental Vector Index & Storage
- [x] **2.1 Persistence & embedding backends (`src/index.ospml`, `src/embed.ospml`, `src/salsa.ospml`):**
  - Persisted `.overwatch/index.json` storing `IndexRecord`s (with sparse vector compression), file digests, cached `JudgeVerdict`s, Salsa red-green dependency cells, and cached findings.
  - Batched embedding clients for `openai-compat`, `ollama`, `gemini`, and deterministic offline `local-hash-v1` (with `provider:model` shorthand and custom `--embedding-url` / `--api-key-env`).
- [x] **2.2 Incremental planner (`src/index.ospml`, `src/salsa.ospml`, `src/engine.ospml`):**
  - Pure diff `Index::planDelta (scanned, existing, model) -> IndexDelta(toEmbed, toEvict, unchanged)` paired with Salsa red-green AST-delta early cutoff (`overwatch::Salsa`) and `--changed <file>` single-file delta updates.
  - Unchanged units make **0** embedder calls; comment-only edits trigger Salsa early cutoff (**0** embeddings, **0** rescoring); modified functions re-embed only themselves; deleted/renamed functions are evicted cleanly.
- [x] **Gate:** Incremental & Salsa tests prove: initial index embeds `N` units → no-op rerun embeds `0` → comment edit triggers early cutoff (`0` embeds) → editing 1 function embeds `1` → deleting 1 file evicts its exact units → switching `model` re-embeds cleanly.

## Phase 3 — `Code → Test` Vector Search & Mechanical Scoring
- [x] **3.1 Pure vector & overlap math (`src/score.ospml`, `src/score_math.lean`, `src/fast_index.ospml`, `src/guard_filter.ospml`, `src/ast_audit.ospml`):**
  - L2 normalization, IDF-weighted cosine similarity with Cauchy-Schwarz sparse candidate pruning, high-precision guard-literal overlap (`GuardFilter`), real AST/CFG structural heuristics (`AstAudit`), Lean 4 `[MATH-CODE]` `ScoreMath`, and deterministic top-`K` sorting.
- [x] **3.2 Partitioned scan engine (`src/score.ospml`, `src/kernel_check.ospml`):**
  - Iterates strictly over `Code` units; queries/filters strictly over same-language-family `Test` units (`[OVERWATCH-TEST-ONLY-NEIGHBORS]`).
  - Walks top-`K` descending and short-circuits below `review_threshold` (`ScoreMath::shouldEarlyStop`).
  - Bands pairs into `Overfitted` / `Suspect` (`>= high_threshold`) and `NeedsReview` (`review_threshold..high_threshold`), pairing mechanical scoring with live dependent-type Proof Kernel checks (`proof::Overfit` + `proof::Sat` + `proof::Hoare` + `proof::Temporal` + `proof::Datalog` + `proof::Logic`, returning honest `unverified` when no structural counterexample is extracted).
- [x] **3.3 Formal verification (`[OVERWATCH-PROOFS]`):**
  - Machine-checked across **94 Lean 4.25.0 theorems** (`0` `sorryAx`, `0` custom axioms; `OverwatchProofs.lean`, `CodeLinkedProofs.lean`, `AlgorithmSoundness.lean`, `CoreCalculusSoundness.lean`), **27 Z3 universal theorems** + **8 mutant falsifications**, **8 `lean4export` theorems** replayed in Osprey's LCF kernel (`Checked::exported`), and live `Inductive::declare` + `Checked::theorem` proofs in `proof::Overfit`:
    1. `scan` output contains zero `Code` neighbors (`OverwatchProofs.filter_tests_excludes_code`, Z3 `T12`, `Overfit::verifyPartitionDisjoint`).
    2. Monotonic early-stop misses zero candidates `>= review_threshold` (`OverwatchProofs.takeAboveThreshold_eq_filter_of_sorted`, `takeAboveThreshold_misses_zero`, Z3 `T11`, auto-extracted Z3 `E4`).
    3. Incremental diff equivalence with full rebuild (`OverwatchProofs.incremental_equiv_full_rebuild`, `incremental_length_eq_full_rebuild`, `planDelta_noop_zero_embeds`, `planDelta_evicts_deleted`, `planDelta_model_switch_reembeds_all`).
- [x] **Gate:** Synthetic multi-language holdouts across all Deslop languages + real `Nimblesite/osprey@cf6cc4c3` vs `109afa13` corpus pass with 100% recall and zero false positives, with zero `Code` units ever leaking into neighbor lists.

## Phase 4 — Optional LLM Judge & Caching
- [x] **4.1 Judge & structured decoder (`src/judge.ospml`):**
  - Sends `(code, test, cosine, shared_literals)` to OpenAI-compatible or Ollama endpoints and decodes typed `JudgeVerdict` (`Overfitted | Legitimate | Uncertain`) via `@osprey/json` (handling fenced JSON and malformed responses cleanly via `Result`).
  - Enforces `max_pairs_per_run` budget guardrail.
- [x] **4.2 Content-hashed verdict cache:**
  - Caches verdicts by `(code.contentHash, test.contentHash, judgeModel)` in `.overwatch/index.json` so unchanged pairs are never re-judged.
- [x] **Gate:** Injectable fake-judge unit tests verify `off|auto|always`, cache hits on reruns, budget cap enforcement, and clean `Result` error reporting on malformed judge responses.

## Phase 5 — Report Generation & CLI (`[OVERWATCH-CLI]`)
- [x] **5.1 Report renderers (`src/report.ospml`, `src/sarif.ospml`):**
  - Deterministic Markdown/CLI table (`--out`), machine-readable JSON (`--json` / `--format json`), SARIF 2.1.0 (`--sarif`), GitHub Actions inline annotations (`--gha-annotations`), and Step Summary (`--summary`).
- [x] **5.2 Shared engine & CLI entry point (`src/engine.ospml`, `src/config.ospml`, `cli/main.ospml`):**
  - Transport-agnostic `Engine` shared by CLI, MCP, and LSP.
  - Subcommands: `overwatch index`, `overwatch scan` (incl. `--rebuild`, `--changed`, `--only`, `--only-files`, `--fail-on`, `--fail-over`), `overwatch status`, `overwatch mcp`, `overwatch lsp`; full `.overwatch.toml` config loader (`[embedding]`, `[scan]`, `[judge]`, `[classify]` incl. `code_globs`, `[mcp]`, `[lsp]`); exit codes `0`/`1`/`2`.
- [x] **Gate:** CLI E2E tests verify exit codes (`0`/`1`/`2`), Markdown + JSON + SARIF outputs, `--rebuild`, and deterministic finding order under GC and ARC (`0 live objects, 0 KiB`).

## Phase 6 — MCP Server Surface (`[OVERWATCH-MCP]`)
- [x] **6.1 JSON-RPC stdio transport (`src/mcp.ospml`, `src/session_signals.ospml`):**
  - Newline-delimited JSON-RPC 2.0 over stdio backed by centralized `SessionSignals::Store`, `@osprey/json` validation, structured `isError: true` / JSON-RPC errors (zero crashes on malformed requests).
- [x] **6.2 MCP tools & resources:**
  - Implemented `overwatch_index`, `overwatch_scan` (incl. `maxFindings`, `mode`, `only`, provider/model overrides, `[mcp] default_judge`), `overwatch_inspect_symbol` (incl. `topK`, `judge`, cached/fresh `verdict`), and `overwatch_status`, plus `overwatch://report/latest` and `overwatch://status`.
- [x] **Gate:** Protocol + live subprocess E2E tests verify `initialize` → `tools/list` → `tools/call` → `resources/read` → incremental cache reuse → `maxFindings` cap → cached verdicts → strict `Test`-only neighbors.

## Phase 7 — LSP Server Surface (`[OVERWATCH-LSP]`) & Dogfooding
- [x] **7.1 LSP stdio server (`src/lsp.ospml`, `src/lsp_views.ospml`):**
  - `Content-Length`-framed JSON-RPC 2.0 handling `initialize` (with `initializationOptions`), `didOpen`, `didClose`, `didSave` (including `Test` & mixed-file edits re-scoring open `Code` docs), optional `didChange` (`trigger = "on_change"`), `workspace/didChangeWatchedFiles`, `shutdown`, and `exit`.
  - Publishes `textDocument/publishDiagnostics` (`overwatch/overfitted`, `overwatch/suspect`, `overwatch/needs-review`) with `relatedInformation` jumping directly to top matching `Test` neighbors.
- [x] **7.2 Hover, CodeLens & CodeActions:**
  - Rich `textDocument/hover` (scores, closest test, shared literals, cached verdict, hypothesis), dual `textDocument/codeLens` (`Inspect` + `Judge`), all 3 `textDocument/codeAction`s (`Run Overwatch LLM Judge`, `Generate anti-overfit target summary`, real `WorkspaceEdit` `// overwatch:ignore <reason>` / `# overwatch:ignore <reason>`), and `workspace/executeCommand` (`overwatch.runJudge`, `overwatch.rescanFile`, `overwatch.openNeighbor`, `overwatch.generateSummary`) with `auto_judge = false` default cost guardrail.
- [x] **7.3 Dogfood on `Nimblesite/osprey`:**
  - Scanned full `Nimblesite/osprey@cf6cc4c3` (2,938 files · 13,604 code functions · 16,423 tests): catches **exact 4 real overfits with 0 false positives** (`missing_plan`, `is_construction`, `reduce_lambda_inner`, `dart/hierarchy.rs::written_type`), and clears fixed `109afa13` corpus to `0` findings. Tuned defaults (`high_threshold = 0.52`, `review_threshold = 0.42`, `literal_weight = 0.25`).
- [x] **Gate:** Full CLI + MCP + LSP + unit test suite (37/37 ARC + 37/37 GC, 490/490 proof kernel ARC + GC, `0 live objects` ARC leak check), `osprey fmt --check`, and all 6 formal proof gates (94 Lean 4.25.0 theorems, 121 audited obligations, 0 assumed) green.

## Phase 8 — VSIX WASM, Native Desktop, CI Gate & Centralized Signals
- [x] **8.1 VS Code VSIX (`vscode/`, `ext/`, `ui/`):** Pure-Osprey WASM extension controller (`overwatch-ext.wasm`) + Osprey Native WebAssembly dashboard (`overwatch-ui.wasm`) + bundled ARC `overwatch` binary packaged as `target/overwatch-vscode/overwatch-0.1.0.vsix`, verified across 36/36 multi-interaction per-language E2E tests (`vsix_per_lang_e2e.py`).
- [x] **8.2 Native Desktop (`desktop/`, `ui/`):** Shared `.ospml` UI compiled for Linux native (`target/overwatch-desktop/overwatch-desktop`, headless self-test green), macOS Swift/AppKit (`desktop/build.sh`), and Windows WinUI 3 (`desktop/build.ps1`).
- [x] **8.3 Deslop-Style GitHub Action CI Gate (`.github/actions/overwatch/action.yml`, `action.yml`, `scripts/ci-gate.sh`, `scripts/corpus-gate.py`):** PR diff-only scoping, SARIF 2.1.0, inline PR annotations, Step Summary, justified suppression discipline, wired into `.github/workflows/ci.yml`.
- [x] **8.4 Centralized Reactive `Signal<T>` Architecture:** Unified compiler-tracked `Signal<T>` stores across `ui/src/signals.ospml`, `ext/src/signals.ospml`, and `src/session_signals.ospml`, enforced by `ui/tests`, `ext/tests`, `signals-architecture.test.mjs`, and `overwatch-gate.test.mjs`.
