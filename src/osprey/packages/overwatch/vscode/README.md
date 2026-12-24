# Overwatch — Overfitting Radar for VS Code

**Overwatch answers one question: are there placeholders left over in your code?**

Built in **Osprey** and **Osprey Native** (`overwatch-ui.wasm` + native ARC `overwatch` CLI/LSP/MCP binary), Overwatch finds code shaped around its tests instead of the real specification across Osprey and 12 other languages.

## Features
- **Osprey Native Dashboard (`Overwatch: Open Dashboard`)**: Real-time master-detail radar showing ranked `Code -> Test` candidates, vector cosine + mechanical signal breakdown, live **Osprey Proof Kernel** refutation checks, and side-by-side Code vs. Mirrored Test evidence.
- **Live LSP Squiggles & Jump-to-Test**: Bundles `overwatch lsp` for incremental diagnostics (`overwatch/suspect`, `overwatch/needs-review`, `overwatch/overfitted`) across 13 languages with `relatedInformation` jumping straight to the mirrored test.
- **Any Embedding Model (`Overwatch: Pick Embedding Model`)**: Switch effortlessly between offline deterministic `local-hash-v1`, local neural `ollama` (`nomic-embed-text`, `qwen3-embedding:0.6b`, etc.), `openai-compat` (OpenAI, Voyage, OpenRouter, vLLM), or `gemini` (`text-embedding-004`).
- **One-Click AI Brief & MCP Server**: Copy structured `anti-overfit` context for any finding or register `overwatch mcp` into `.mcp.json`.
