# Overwatch (`@osprey/overwatch`)

Osprey-native vector-indexed overfitting hunter ([`docs/specs/tooling/Overwatch.md`](../../../../docs/specs/tooling/Overwatch.md), `[OVERWATCH]`).

Indexes every function in a codebase tagged strictly as `Code` or `Test`, updates its vector store incrementally, scans every `Code` function against `Test`-only nearest neighbors, optionally invokes an LLM judge with content-hashed caching, and exposes **CLI**, **MCP**, and **LSP** interfaces over one shared engine.

## Usage

```bash
# Build native binary (ARC memory manager)
osprey src/osprey/packages/overwatch --compile --memory=arc -o target/overwatch

# CLI (default offline local embedder, or pick any embedding provider & model)
./target/overwatch index  <path> [--rebuild] [--provider local|ollama|openai-compat|gemini] [--model <id|provider:id>]
./target/overwatch scan   <path> [--model ollama:nomic-embed-text] [--embedding-url http://127.0.0.1:11434] [--top-k 10] [--threshold 0.52] [--review 0.42] [--json out.json] [--out out.md] [--fail-on none|overfitted|suspect|review]
./target/overwatch scan   <path> --provider openai-compat --model text-embedding-3-large --api-key-env OPENAI_API_KEY
./target/overwatch scan   <path> --model gemini:text-embedding-004
./target/overwatch status <path>

# MCP server (stdio JSON-RPC 2.0)
./target/overwatch mcp <path> [--provider ...] [--model ...]

# LSP server (stdio Content-Length JSON-RPC 2.0)
./target/overwatch lsp <path> [--provider ...] [--model ...]
```

## Corpus

Real overfitting incidents discovered via `anti-overfit` are recorded in [`corpus/manifest.json`](corpus/manifest.json) (`cf6cc4c3` vulnerable vs. `50e008be` failing permutations vs. `109afa13` general fixes). No duplicate source files are stored in the repository; benchmarks materialize exact files on demand from git history via `git show <sha>:<repo_path>`.
