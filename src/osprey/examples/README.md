# Osprey Examples

The showcase examples live in **[osprey-examples](https://github.com/Nimblesite/osprey-examples)**: the AST map, the Clean Architecture to-do port, the Git CMS, Talon Bank's server, the effect handlers beside Koka and OCaml, the graphics scenes, the iPhone counter, the tensor backends, the four-flavor project, the stateful HTTP server, the TUI API browser and the profiling programs. They build with the released compiler, and `make split-canaries` runs every one of their checks against this build before a change merges ([EXAMPLES-CANARY]). The compiler, formatter and language server tests that read them use the clone `make _checkout_examples` puts in `target/downstream/osprey-examples`.

What stays here is what the compiler's own tests read. Two showcase examples also keep a copy here, so a break shows up without a clone ([EXAMPLES-CANARY-IN-REPO]); read them in osprey-examples:

| Folder | What it is |
| --- | --- |
| [`handlers/`](handlers/README.md) | In-repo copy of the [effect handlers](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/handlers) |
| [`cleanarch_todo/`](cleanarch_todo/README.md) | In-repo copy of the [Clean Architecture to-do](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/cleanarch_todo) |
| [`failscompilation/`](failscompilation) | Programs the compiler must reject, each with its expected diagnostic |
| [`proof/`](proof) | The proof kernel's corpora and the emitted-IR proof coverage |
| [`disciplines/`](disciplines) | Discipline programs the checker holds to their rules |
| [`wasm/`](wasm/README.md) | The WebAssembly target's programs and its browser page |
| [`python/`](python) | The Python target's interop program, which `src/toolchain/python` tests |
| [`clojure/`](clojure/README.md) | Clojure programs, checked against the output of Clojure itself |
| [`testing/`](testing) | A small project the `osprey test` and hunt inventories use |

## Syntax flavors

A syntax flavor is a way to write Osprey: Default uses braces, ML uses indentation and curried calls, Python flavor uses Python syntax and TypeScript flavor uses TypeScript syntax. All four share the compiler, types and effects.

| Selector | Effect |
| --- | --- |
| `.ospml` extension | ML flavor |
| `// osprey: flavor=ml` leading marker | ML flavor |
| `--flavor ml` CLI flag | ML flavor |
| `.osp` extension (default) | Default flavor |
| `.py` extension passed directly to the compiler | Python flavor; examples start with `# osprey: flavor=python` |
| `# osprey: flavor=python` marker | Python flavor |
| `--flavor python` CLI flag | Python flavor |
| `// osprey: flavor=typescript` marker, or a `.ts` file listed in `typescript_sources` | TypeScript flavor |
| `--flavor typescript` CLI flag | TypeScript flavor |
| `.clj` extension or `;; osprey: flavor=clojure` marker | Clojure flavor |

Precedence: **flag > marker > extension > Default**. Without a flag, a marker that conflicts with the extension is an error. Choose one syntax flavor per file and import across flavors in a project. Projects select Python-flavor files explicitly through `python_sources` or a `.py` entry in `osprey.toml`; other `.py` files are ignored. See the [Python-flavor project example](../../toolchain/website/src/docs/flavors.md). Osprey Native's [Issue Inbox](https://github.com/Nimblesite/osprey-native/blob/main/src/osprey/examples/mobile/README.md) combines a Default C ABI entry file with shared ML modules.

The differential harness ([`../../toolchain/crates/run_test_corpus.sh`](../../toolchain/crates/run_test_corpus.sh))
discovers programs additively across both flavors. A `.osp`/`.ospml` twin that
produces identical output shares a single `.expectedoutput` file — one golden
proving both flavors print the same bytes.

## Directory layout

- **`../tests/regressions/`** — working programs that compile and run; output is checked
  byte-for-byte against `.expectedoutput`. Subfolders: `basics/`, `db/`,
  `effects/`, `fiber/`, and `http/`.
- **`../tests/flavors/`** — paired Default/ML executable documentation with
  internal state assertions and edge cases.
- **`failscompilation/`** — programs the compiler must reject, each paired with the
  expected diagnostic.
- **[Issue Inbox](https://github.com/Nimblesite/osprey-native/blob/main/src/osprey/examples/mobile/README.md)** (Osprey Native) — the same reactive issue inbox on iOS and Android, with Osprey modules defining the native screen tree, state, SQLite persistence, GitHub requests, and triage workflows.

## Mobile targets

The compiler builds for iPhone and Android: see the [iOS target](../../../docs/specs/platforms/0038-iOSTarget.md), the [Android target](../../../docs/specs/platforms/0039-AndroidTarget.md) and the [shared application boundary](../../../docs/specs/applications/0040-ReactiveMobileApplications.md). WebAssembly and the mobile C ABI targets reject unsupported capabilities, including resumable effects, at compile time. Osprey Native's [Issue Inbox](https://github.com/Nimblesite/osprey-native/blob/main/src/osprey/examples/mobile/README.md) is a full app on both.

## Paired flavor tests (`../tests/flavors/`)

Each exercises a distinct ML-surface feature and runs today:

| Suite | ML feature exercised |
| --- | --- |
| `smoke/` | layout basics, top-level bindings, and interpolation |
| `functions/` | currying, closures, higher-order calls, nesting, and recursion |
| `matching/` | offside-rule matches, literal arms, and wildcard branches |
| `effects/` | handler-owned `mut` state and `:=` mutation |
| `workflows/` | Results, partial application, matching, and pipelines together |
| `operators/` | operator syntax and precedence |
| `text_and_pipelines/` | text operations and pipeline composition |

ML `add x y = x + y` is curried: it lowers to Default `fn add(x) = fn(y) => x + y`. For a flat multi-parameter function, ML uses `add (x, y) = x + y`, matching Default `fn add(x, y) = x + y`. The parentheses group arguments; Osprey has no tuples. Paired tests compare the corresponding forms' ASTs and emitted LLVM IR.

## Must-reject fixtures (`failscompilation/`)

Every file here is an ill-formed program the language defines as a compile error.
The must-reject suite in
[`../../toolchain/crates/osprey-cli/tests/examples_compile.rs`](../../toolchain/crates/osprey-cli/tests/examples_compile.rs)
runs each one through the pipeline and requires rejection. The bar is ZERO
escapes — a fixture the compiler *accepts* names itself in the failure and
breaks CI. Never add one without confirming it is actually rejected.

- **Negatives use `.ospo`.** That extension is not a source extension anywhere in
  the toolchain — no harness, build, or editor path compiles it — so a broken
  program can sit next to working examples without any suite trying to run it.
  `find … -name '*.ospo'` is exactly how both harnesses discover this corpus.
- **An ML negative is `.ospo` plus a leading `// osprey: flavor=ml` marker** —
  never a bare `.ospml`, which no harness discovers. `.ospo` implies no flavor
  (`flavor_from_extension` has no opinion on it), so the marker alone selects the
  ML frontend with no extension/marker conflict, and the marker path and
  `--flavor ml` produce byte-identical diagnostics. The `ml_*.ospo` fixtures pin
  the ML-specific rejection paths: removed `handle ... in/do` forms
  ([`[FLAVOR-ML-HANDLER]`](../../../docs/specs/language/0024-MLFlavorSyntax.md)), offside-rule
  violations `[FLAVOR-ML-LAYOUT]`, unterminated `(** … *)`
  `[FLAVOR-ML-COMMENTS]`, `->` where a clause needs `=>` `[FLAVOR-ML-MATCH]`, and
  Default-flavor spellings (`{ … }` records, the `?` sigil) that the ML lexer
  refuses outright `[FLAVOR-BOUNDARY]`.
- **Each fixture pairs with `<name>.ospo.expectedoutput`** holding the compiler's
  real stderr, captured verbatim. The Rust test `failscompilation_corpus_matches_its_expected_diagnostics` compares every fixture's diagnostics byte-for-byte. The shell ratchet separately checks for a nonzero exit.
- **A case the compiler cannot reject yet is parked with `.notimplemented`** (for
  example `infinite_handler_recursion.notimplemented`). The extension keeps it
  out of discovery so it neither passes nor inflates the ratchet; rename it back
  to `.ospo` when the validation lands.

## Running the paired flavor smoke tests

```bash
# Default flavor
osprey test src/osprey/tests/flavors/smoke/smoke.test.osp

# ML flavor
osprey test src/osprey/tests/flavors/smoke/smoke.test.ospml
```

The flavor is resolved automatically from the extension; add `--flavor ml` only to
force the ML surface on a file without the `.ospml` extension or marker.

