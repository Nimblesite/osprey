# Repo size audit [REPO-SIZE-AUDIT]

Measured 2026-12-19 on `dart-docs-page` at `c92582cca` with `git ls-files | wc -l`, after the package manager, Perception, Osprey Native, Osprey AI, Osprey Flutter and the showcase examples moved out ([REPO-SPLIT]).

## Answer

- **Flutter is fully out.** No tracked path contains `flutter`.
- **The 540,718 lines Deslop analyses are the compiler, its runtime, its tests and the in-repo packages.** Nothing from a split repository is left in that figure.
- **The repository tracks 3.7M lines in total.** Most of it is media, proof exports and generated parsers that Deslop never counts.

## What Deslop counts (about 540K lines)

| Area | Lines | Notes |
| --- | ---: | --- |
| Rust, `src/toolchain/crates` | 298K | see the crate table below |
| Osprey tests, `src/osprey/tests` | 73K | `regressions` 34K, `core` 16K, `effects` 13K |
| Osprey packages, `src/osprey/packages` | 80K | `ferroui` 32K, `re` 12.6K, `fastapi` 7K, `jinja2` 6K, `express` 5K, `chromecast` 4.5K |
| Hand-written C and headers | 72K | almost all `src/toolchain/compiler/runtime` |
| TypeScript | 44K | `src/toolchain/vscode-extension`: `test` 26K, `client` 13K |
| Python flavor sources | 35K | packages and scripts |
| Lean | 22K | proofs |
| Scripts, `scripts/` | about 20K | CI, packaging, proof tooling |

Some of these rows overlap (Python and Lean files live inside the package and test rows), so the column does not sum to 540K.

### Rust crates

| Crate | `src` | `tests` |
| --- | ---: | ---: |
| `osprey-cli` | 26K | 36K |
| `osprey-types` | 60K | 0 |
| `osprey-syntax` | 55K | 6K |
| `osprey-codegen` | 50K | 0 |
| `osprey-lsp` | 22K | 0 |
| `osprey-project` | 13K | 6K |
| `osprey-ast` | 8.7K | |
| `osprey-wasm` | 4.9K | |
| `osprey-profiler` | 4.0K | |
| `osprey-math` | 2.8K | |
| `osprey-fmt` | 1.4K | |
| `lsp-profiler-osprey` | 1.3K | |

The Dart flavor is about 36K of this (`osprey-syntax/src/dart`, the `dart*` tests and `src/osprey/tests/flavors/dart`). `.deslop.toml` excludes it from the duplication figure.

## What Deslop does not count (about 3.1M lines)

| Area | Lines | What it is |
| --- | ---: | --- |
| `src/toolchain/website` | 2.2M | almost all binary media counted as lines: `.mp4` 1.96M, `.png` 193K, `.gif` 39K, `.webp` 27K |
| `src/osprey/examples/proof` | 319K | 305K is `.ndjson` proof exports: `lean-core` 145K, `openai-number-theory` 131K |
| `src/toolchain/tree-sitter-osprey-ml` | 245K | generated `parser.c`, `grammar.json`, `node-types.json` |
| `src/toolchain/tree-sitter-osprey` | 111K | the same, for the default flavor |
| `docs/designs` | 69K | website and logo design assets |
| `src/toolchain/vscode-extension/media` | 39K | extension media |
| `src/toolchain/benchmarks` | 41K | excluded in `.deslop.toml` |

## Candidates to cut

Not checked: whether each of these can be regenerated at build time. That check comes before any deletion.

1. **Proof `.ndjson` exports (305K lines).** If `lean-core` and `openai-number-theory` are exporter output, they are build output under [REPO-NO-ARTIFACTS] and belong in a CI artifact or a fetch step.
2. **Generated tree-sitter parsers (356K lines).** `tree-sitter generate` rebuilds them from `grammar.js`. Editors that fetch grammars from git may need the generated files committed, so confirm what the Zed extension and other consumers require first.
3. **Website video (`.mp4`).** It dominates clone size. Hosting it outside git (release assets or object storage) shrinks every clone and CI checkout.
4. **`ferroui` (32K lines).** By far the largest in-repo package; AGENTS.md keeps the FerroUI host here on purpose, so this is a size note, not a recommendation.
