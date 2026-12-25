# Overwatch — Overfitting Radar for VS Code

**Overwatch answers one question: are there placeholders left over in your code?**

Built in **Osprey** and **Osprey Native** (`overwatch-ui.wasm` + `overwatch-ext.wasm` + native ARC `overwatch` CLI/LSP/MCP binary), Overwatch finds code shaped around its tests instead of the real specification across the languages your repo uses ([`src/classify.ospml`](../../osprey/packages/overwatch/src/classify.ospml)).

## Features
- **Osprey Native Dashboard (`Overwatch: Open Dashboard`)**: Real-time master-detail radar showing ranked `Code -> Test` candidates, similarity & shared AST-literal breakdown, companion **LLM Judge** verdicts, and side-by-side Code vs. Mirrored Test evidence.
- **Live LSP Squiggles, CodeLens, CodeActions & Jump-to-Test**: Bundles `overwatch lsp` for incremental diagnostics (`overwatch/suspect`, `overwatch/needs-review`, `overwatch/overfitted`) with `relatedInformation` jumping straight to the mirrored test, plus Hover, CodeLens, LLM Judge, anti-overfit target summaries, and justified inline suppression.
- **Any Embedding Model (`Overwatch: Pick Embedding Model`)**: Switch between offline deterministic `local-hash-v1`, local neural `ollama` (`nomic-embed-text`, `qwen3-embedding:0.6b`, etc.), `openai-compat` (OpenAI, Voyage, OpenRouter, vLLM), or `gemini` (`text-embedding-004`).
- **One-Click AI Brief & MCP Server**: Copy structured `anti-overfit` context for any finding or register `overwatch mcp` into `.mcp.json`.
