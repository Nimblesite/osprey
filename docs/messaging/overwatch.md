# Writing about Overwatch

This brief governs every word about Overwatch: the README, VS Code Marketplace listing, desktop app copy, docs, talks, and posts. Pair it with [Writing about Osprey](./osprey.md).

## The answer

> **Overwatch answers one question: are there placeholders left over in your code?**

Second sentence, when there is room:

> **It finds code shaped around its tests instead of the real problem — across the languages your repo uses, from your editor, desktop app, CLI, MCP server, or CI, and says what in each function's source ties it to its tests.**

Every longer pitch expands these two sentences and never replaces them. Lead with the problem every developer using AI agents or fast iteration already recognizes: green tests hiding shortcut code that only works for the test inputs. Lead with plain words ("placeholders", "code shaped around its tests"), never with vector-math or formal-methods jargon.

## The test

Good Overwatch copy answers three questions immediately:

- **What does it do?** Answers whether there are placeholders left over in your code (functions shaped around test fixtures instead of the general specification).
- **Where does it work?** Across the languages your repo uses (matching every language Deslop supports and more), live in VS Code, the native desktop app, CLI, LSP, and MCP.
- **Why is it different?** Compares production code strictly against tests and names the guard, arity or branch in the source that mirrors them.

If the reader has to decode embeddings or formal methods before answering those three questions, the copy is off message.

## Why placeholders survive green CI

Modern codebases pass CI while still carrying unfinished shortcuts:

- **Fixture mirroring:** production code embeds the exact strings, paths, or counts asserted by its unit tests instead of parsing or computing them.
- **Surface heuristics:** a function guesses from capitalization, prefixes, or one magic token because every test case happened to follow that shape.
- **Half-implemented branches:** the tested path returns the expected value while sibling branches fall back to stubs, empty defaults, or unreachable shortcuts.

Linters check syntax and style. Test suites check the inputs you already wrote. Neither asks whether the implementation actually generalizes beyond its own tests. Overwatch does.

## How Overwatch works

Explain the pipeline in four concrete steps:

1. **Read the language's AST and label every unit `code` or `test`.** Overwatch uses real parsers where available (`osprey --ast-json` for Osprey, Python's stdlib `ast` for Python, and a polyglot JSON AST protocol, with a built-in fallback across all supported languages in [`src/classify.ospml`](../../src/osprey/packages/overwatch/src/classify.ospml)).
2. **Watch files live and update incrementally via Salsa.** Editing or saving a file re-parses only that file's AST delta (`overwatch::Salsa` red-green early-cutoff cache — comment-only edits short-circuit with zero embeddings or rescoring, and no manual Rescan button is needed). Use the built-in offline model with zero API keys, or point Overwatch at Ollama, Gemini, or any OpenAI-compatible embedding endpoint.
3. **Compare production code only against tests.** For every `code` unit, Overwatch retrieves only the nearest `test` units — never other production code — and flags pairs that match too closely on vector similarity, shared test literals, and AST shortcut signals.
4. **Combine every check in one engine (and optional LLM judge).** Overwatch pairs similarity to tests with what the function's own source shows: comparisons and substring searches against literals its tests hold, a fixed arity, a decision made on letter case, a branch that skips what its sibling applies.

## One codebase, all Osprey, every workflow

All Overwatch implementation code is written in Osprey (any syntax flavor — ML, Default, Python flavor, TypeScript flavor — plus Lean `[MATH-CODE]` formulas compiled to Osprey). Rust, C, C++, and other native rewrite languages are strictly banned in Overwatch; thin editor/OS packaging shells (such as VS Code's Extension Host loader for `overwatch-ui.wasm`) only host the compiled Osprey artifacts. Overwatch ships across five surfaces from the same engine and shared Osprey Native UI:

| Surface | For | Runs via |
| --- | --- | --- |
| **VS Code extension (VSIX)** | Live editor diagnostics, Quick Fixes, sidebar tree, and model switcher | Pure Osprey Native WebAssembly dashboard + bundled ARC binary |
| **Native desktop app** | Reviewing findings across repositories without opening an IDE | Shared `.ospml` UI on Swift (macOS), WinUI 3 (Windows), and native Linux |
| **CLI** | Local audits and CI gates (`scan`, `index`, `inspect`, `status`) | Single ahead-of-time compiled ARC binary |
| **LSP server** | Any editor that speaks the Language Server Protocol | `overwatch lsp` over stdio |
| **MCP server** | AI coding agents auditing their own patches before handing them back | `overwatch mcp` over stdio |

Name Windows whenever you list desktop platforms, and name which host draws on each OS (Swift on macOS, WinUI 3 on Windows, native host on Linux).

## Entity clarity

| Entity | Definition to use |
| --- | --- |
| **Overwatch** | A live placeholder and overfitting detector for a codebase and the coding agents working in it. |
| **Placeholder / Overfitted code** | Production logic shaped to satisfy specific test fixtures instead of the general specification. |
| **Code/Test partition** | Strict separation ensuring every indexed unit is tagged `Code` or `Test`, and `Code` is matched only against `Test`. |
| **Structural evidence** | What in a function's own source ties it to its tests, stated in plain words. Read from the source; nothing is executed or proved. |
| **LSP server** | The process that shows live overfitting diagnostics and Quick Fixes in the editor. |
| **MCP server** | The process a coding agent calls to check its own edits for leftovers before finishing. |

## By audience

- **Teams shipping with AI coding agents:** "Green tests don't prove the agent finished the feature. Overwatch checks whether there are placeholders left over in your code before the PR lands."
- **Individual developers:** "Point Overwatch at your repo or install the VS Code extension. It highlights functions shaped around their test fixtures and shows the exact input that breaks them."
- **Compiler, library, and backend engineers:** "Run `overwatch scan` in CI or over MCP. It compares code only against tests, skips unchanged files, and names the evidence in the source for every finding."
- **Verification and security engineers:** "Scoring math is compiled from Lean 4, bounds are checked statically with `@osprey/bounded`, and two integer clamps are proved in Lean. Detection is a heuristic measured on a corpus; nothing is proved about the scanned code."
- **Skeptics:** "Run Overwatch against our real regression corpus (`cf6cc4c3` -> `109afa13`): it catches all 3 real overfits on the buggy commit and reports 0 false positives on the fixed commit." Then link [Qualifications to preserve](#qualifications-to-preserve).

## Wording

- **Lead with the question:** "Are there placeholders left over in your code?" Keep it direct and unintimidating.
- **Say "code shaped around its tests" or "placeholders"** before introducing the technical term "overfitting".
- **Never count the languages in copy:** link to [`src/classify.ospml`](../../src/osprey/packages/overwatch/src/classify.ospml) (the single source of truth) so docs never go stale as new language parsers land.
- **Show, don't tell:** use screenshots of the real desktop app and real VS Code WebAssembly dashboard, plus real CLI/LSP output on real commits. Never use mockups or fake HTML shells in place of the real app.
- **No hype:** avoid "revolutionary", "complete", "effortless", "AI-powered", or "the only tool".
- **Never promise "zero bugs" or "proves correctness":** Overwatch finds suspicious test-shaped implementations and names the evidence in the source; it is a starting point for review, not a replacement for specifications or human review.

## Qualifications to preserve

Keep each boundary next to the claim it qualifies:

- **AST extraction:** Osprey (`.osp` / `.ospml`) uses `osprey --ast-json` and Python (`.py`) uses `python3` stdlib `ast` directly; other languages use the polyglot JSON AST protocol when configured and fall back to Overwatch's built-in multi-language unit extractor. Never claim tree-sitter or native compiler ASTs are bundled for every supported language today.
- **No proof claims:** Overwatch does not run or prove anything about scanned code. Never say "refuted", "counterexample", "verified" or "proof kernel" about a finding.
- **Embeddings:** the default `local-hash-v1` provider runs offline with deterministic hashed multi-view vectors and zero external dependencies; semantic cross-paraphrase recall improves when users select an external embedding model (`ollama`, `openai-compat`, or `gemini`).
- **LLM judge:** optional and off by default unless configured; mechanical scoring and source checks run locally without network calls.
- **Benchmark corpus:** `corpus/manifest.json` records git commit references and expected findings rather than copying whole repositories into the package.

Update a claim whenever its implementation or verification changes.
