# Dependency audit [DEPS-AUDIT]

Audit of every tracked manifest (Cargo, npm, pip, Lean, GitHub Actions, Docker) for vulnerable, outdated, unused and duplicate dependencies. Tools: `cargo deny check advisories`, `cargo outdated`, `cargo machete`, `cargo tree -d`, `npm audit`, `npm outdated`, `actionlint`, plus a grep audit of every npm and Python dependency.

## Vulnerabilities

None. `cargo deny` reports clean advisories, and `npm audit` finds 0 vulnerabilities in all seven npm projects.

The five `overrides` in `src/toolchain/vscode-extension/package.json` are still needed. Removing them brings back 12 advisories, 3 of them high (serialize-javascript RCE through `@vscode/test-cli`).

## Changes

| Area | Change |
|---|---|
| Rust | `cargo update`; oxc 0.158 → 0.161 (the TypeScript flavor migrated to `ObjectPropertyKind::MethodProperty` and `PropertyKey::is_computed`, with the same diagnostics); `syn` 2 → 3 in osprey-proof-coverage; cargo-machete now runs clean |
| npm | tree-sitter-cli 0.27.2 (both grammars regenerate byte-identically); playwright 1.65.2 in cms/tests and the website; vscode-extension in-range bumps; website eleventy 3.1.8, mermaid 12.4.1, sql.js 1.17.0, typediagram-core 0.14.0 |
| Consolidated | the website's direct markdown-it 15 (used by one test) moves to the 14.x that eleventy and techdoc ship, leaving one copy; the last `@v4` GitHub actions move to the majors every other job uses |
| Removed | `src/uv.lock`: it locked zero packages for a pyproject that declares no project |
| Hardened | `superfly/flyctl-actions` was used from a moving `@master` and is now pinned by SHA; dependabot also watches `scripts/typescript` and `cms/tests` |

## Kept on purpose

| Item | Why it stays |
|---|---|
| TypeScript 5.9 in vscode-extension (scripts/typescript uses 7.0) | `scripts/verify-unused-exports.mjs` uses the compiler's JS API, which TypeScript 7 does not ship |
| Lean v4.25.0 and lean4export/lean4checker revs | the proof kernel reads exactly the NDJSON 3.1.0 those revs write |
| `@types/node` 20.17.50, `@types/vscode` ^1.96 | they match `engines.node` and `engines.vscode` |
| playwright-core 1.63.0 in vscode-extension | it drives VS Code's Electron over CDP; a bump needs a full extension-suite run |
| express 5.3.0 exact in express/oracle | the oracle reproduces the upstream package version |
| jinja2 (dataset-audit extra) | transformers' `apply_chat_template` needs it but does not declare it |
| `proc-macro2` in osprey-proof-coverage | it only enables `span-locations`; ignored in cargo-machete metadata |
| hyperfine 1.19.0 in the devcontainer | 2.0 is a major release |
| Duplicate crates (syn 2/3, hashbrown, bitflags 1/2, wasm-encoder 0.227/0.244) | they come from oxc's phf, lspkit's dashmap, lsp-types and zed_extension_api; all are already at their latest versions |
