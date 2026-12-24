# Delivery Plan: Overwatch (Vector-Indexed Overfitting Hunter)

Normative specification: [`docs/specs/tooling/Overwatch.md`](../../specs/tooling/Overwatch.md) (`[OVERWATCH]`). Messaging brief: [`docs/messaging/overwatch.md`](../../messaging/overwatch.md) — *"Overwatch answers one question: are there placeholders left over in your code?"*

**Goal:** Ship Overwatch as an Osprey-native tool (`src/osprey/packages/overwatch/`) with shared CLI, MCP, LSP, VS Code VSIX (Osprey Native WASM), and Native Desktop (Swift / WinUI 3 / Linux) surfaces over one incremental engine that indexes codebase functions into a `Code`/`Test`-partitioned vector store, scans every `Code` function against `Test`-only neighbors using mechanical similarity + Osprey Proof Kernel refutation + optional LLM judgment, and surfaces actionable overfitting findings.

**Constraints (`AGENTS.md`, `[OVERWATCH-OSPREY-ONLY]`):**
- **100% Osprey** (any syntax flavor: `.ospml`, `.osp`, Python flavor, TypeScript flavor, plus Lean `[MATH-CODE]` compiled by `osprey math`). **Rust, C, C++, etc. are strictly banned in Overwatch.**
- Zero panics (`Result<T, E>` + effects everywhere), files < 500 LOC, functions < 20 LOC.
- All I/O (filesystem, vector store, embeddings, LLM judge) behind effects so tests run deterministically with fake handlers under GC, ARC, and Ownership.
- Pure math/partition/diff/cutoff logic formally verified in Lean/Z3 and overfitting counterexamples checked live by Osprey's proof kernel (`proof::Strings` + `proof::Overfit`).

---

## Phase 1 — Core Types, Partitioning & Unit Extraction
- [ ] **1.1 Package scaffold:** Create `src/osprey/packages/overwatch/` (`osprey.toml`, `src/types.ospml`, `src/classify.ospml`, `src/extract.ospml`).
- [ ] **1.2 Strict `Code` vs `Test` classifier (`[OVERWATCH-PARTITION]`):**
  - Path/glob matcher (`tests/`, `*.test.*`, `*_test.*`, `.overwatch.toml` overrides).
  - Language-aware inline test detection (Osprey `test(...)`, Rust `#[cfg(test)]`/`#[test]`, Dart/TS `test(...)`/`it(...)`).
- [ ] **1.3 Function & literal extractor:**
  - Extract function units `(id, symbol, path, startLine, endLine, source, contentHash, literals)` for Osprey (via canonical AST / existing parser hooks), Rust, C, and Dart/TS.
  - Skip trivial functions below `min_lines` and normalize whitespace/comments for stable `contentHash`.
- [ ] **Gate:** Unit tests verify 100% of extracted units have exact `Code | Test` tags with zero misclassification on mixed files (e.g., Rust files with inline `#[cfg(test)] mod tests`).

## Phase 2 — Incremental Vector Index & Storage
- [ ] **2.1 Effects & persistence (`src/store.ospml`, `src/embed.ospml`):**
  - Define `OverwatchStore` effect (load/upsert/evict `IndexRecord` and cached `JudgeVerdict`) backed by SQLite/binary file under `.overwatch/`.
  - Define `Embedder` effect with batched embedding requests (OpenAI-compatible & local Ollama endpoints) + fake deterministic embedder for tests.
- [ ] **2.2 Incremental planner (`src/diff.ospml`):**
  - Pure diff `(scanned_units, stored_manifest, model_id) -> IndexDelta(toEmbed, toEvict, unchanged)`.
  - Verify unchanged units make **0** embedder calls; modified functions re-embed only themselves; deleted/renamed functions are evicted.
- [ ] **Gate:** Incremental tests prove: initial index embeds `N` units → no-op rerun embeds `0` → editing 1 function embeds `1` → deleting 1 file evicts its exact units → switching `model` re-embeds cleanly.

## Phase 3 — `Code → Test` Vector Search & Mechanical Scoring
- [ ] **3.1 Pure vector & overlap math (`src/score.ospml`):**
  - L2 normalization, dot-product cosine similarity, literal Jaccard overlap, combined mechanical score, and top-`K` heap/sort.
- [ ] **3.2 Partitioned scan engine (`src/scan.ospml`):**
  - Iterate strictly over `Code` units; query/filter strictly over `Test` units (`[OVERWATCH-TEST-ONLY-NEIGHBORS]`).
  - Walk top-`K` descending and short-circuit below `review_threshold`.
  - Band pairs into `Suspect` (`>= high_threshold`) and `NeedsReview` (`review_threshold..high_threshold`).
- [ ] **3.3 Formal verification (`[OVERWATCH-PROOFS]`):**
  - Prove in Lean + replay in Osprey proof kernel:
    1. `scan` output contains zero `Code` neighbors.
    2. Monotonic early-stop misses zero candidates `>= review_threshold`.
    3. Incremental diff equivalence with full rebuild.
- [ ] **Gate:** Synthetic overfitting corpus (deliberately test-shaped functions vs. general functions) ranks overfitted pairs at top-1 with zero `Code` units ever leaking into neighbor lists.

## Phase 4 — Optional LLM Judge & Caching
- [ ] **4.1 Judge effect & structured decoder (`src/judge.ospml`):**
  - `OverfitJudge` effect sending `(code, test, cosine, shared_literals)` and decoding typed `JudgeVerdict` (`Overfitted | Legitimate | Uncertain`) via `@osprey/json`.
  - Enforce `max_pairs_per_run` budget guardrail and graceful `Result` error handling on timeout/rate-limit.
- [ ] **4.2 Content-hashed verdict cache:**
  - Cache verdicts by `(code.contentHash, test.contentHash, judgeModel)` in `OverwatchStore` so unchanged pairs are never re-judged.
- [ ] **Gate:** Fake-judge E2E tests verify `--judge=off|auto|always`, cache hits on reruns, budget cap enforcement, and clean `Result` error reporting on malformed judge responses.

## Phase 5 — Report Generation & CLI (`[OVERWATCH-CLI]`)
- [ ] **5.1 Report renderers (`src/report.ospml`):**
  - Deterministic Markdown/CLI table + machine-readable JSON (`overwatch-report.json`) with incremental stats, scores, shared literals, verdicts, and suggested adversarial permutations.
- [ ] **5.2 Shared engine & CLI entry point (`src/engine.ospml`, `src/main.ospml`):**
  - Factor `OverwatchEngine` cleanly behind a transport-agnostic API so CLI, MCP, and LSP share identical indexing, scanning, and caching semantics.
  - Subcommands: `overwatch index`, `overwatch scan`, `overwatch status`, `overwatch mcp`, `overwatch lsp`, config loading (`.overwatch.toml`), and exit-code policy (`--fail-on`).
- [ ] **Gate:** CLI E2E tests verify exit codes (`0`/`1`/`2`), Markdown + JSON outputs, and deterministic finding order under GC, ARC, and Ownership.

## Phase 6 — MCP Server Surface (`[OVERWATCH-MCP]`)
- [ ] **6.1 JSON-RPC stdio transport (`src/mcp.ospml`):**
  - Newline-delimited JSON-RPC 2.0 over stdio (`stdin`/`stdout`), logging strictly to `stderr`, `@osprey/json` schema validation, graceful error responses (zero crashes on malformed requests).
- [ ] **6.2 MCP tools & resources:**
  - Implement `overwatch_index`, `overwatch_scan`, `overwatch_inspect_symbol`, and `overwatch_status` tools plus `overwatch://report/latest` and `overwatch://status` resources over `OverwatchEngine`.
- [ ] **Gate:** Protocol tests drive `overwatch mcp` end-to-end with initialize → tool calls → incremental re-index after a file edit → verify `0` re-embeddings for unchanged units and strict `Test`-only neighbors.

## Phase 7 — LSP Server Surface (`[OVERWATCH-LSP]`) & Dogfooding
- [ ] **7.1 LSP stdio server (`src/lsp.ospml`):**
  - `Content-Length`-framed JSON-RPC 2.0 handling `initialize`, `textDocument/didOpen`, `textDocument/didSave`, optional debounced `didChange`, `workspace/didChangeWatchedFiles`, and `shutdown`.
  - Publish `textDocument/publishDiagnostics` (`overwatch/overfitted`, `overwatch/suspect`, `overwatch/needs-review`) with `relatedInformation` jumping directly to the nearest `Test` neighbor's `(uri, range)`.
- [ ] **7.2 Hover, CodeLens & CodeActions:**
  - Implement `textDocument/hover` (scores + shared literals + cached verdict), `textDocument/codeLens`, `textDocument/codeAction`, and `workspace/executeCommand` (`overwatch.runJudge`, `overwatch.rescanFile`, `overwatch.openNeighbor`) with `auto_judge = false` cost guardrail by default.
- [ ] **7.3 Dogfood on `Nimblesite/osprey`:**
  - Run `overwatch scan` (and connect `overwatch mcp` / `overwatch lsp`) against the Osprey compiler + runtime + packages, validate top findings with `anti-overfit`, and tune default `high_threshold` / `review_threshold` / `literal_weight` from real precision/recall measurements.
- [ ] **Gate:** Full CLI + MCP + LSP test suite passes under GC, ARC (0 live objects), and Ownership, `osprey fmt --check` clean, and Lean proof gates green.
