# Checked documentation examples and video tutorials

**Open issues:** [#159](https://github.com/Nimblesite/osprey/issues/159) spec clarity audit

> 🟥 **Missing examples must fail CI** [DOC-EXPORT-EXAMPLE-REQUIRED] [LINT-LEVELS]. On 2026-12-14 the v0.41.0 compiler reported no missing example in any package remaining in this repository.
>
> - [x] (`c73702b9a`: `make _check_programs` lowers every manifest with `--warnings-as-errors`, which reports what `--check` reports; `test-check-programs.mjs` holds the export without an example, the same one with an example that `--doctests` runs, and an application) **CI runs the analyzer over every project, and any error fails the build.** Every manifest in the repository is covered: each package under `src/osprey/packages/`, each example app and each test project. The command is `osprey <project> --check`, the same analysis the language server publishes. An error-severity finding of any rule turns the required `CI` check red. This gap is how about 1,000 errors reached main: the editor shows them as errors (for example `exported function `Cast::cast` has no example` in `src/osprey/packages/chromecast/src/cast.py:35`, plus `Cast::status`, `Cast::stop_all`, `Discovery::browse`, `Discovery::named`, `Dns::run`, `Dns::discover` and every export in `hex.py`), yet no CI job runs the analyzer project by project. A test proves the gate: a fixture package with one export and no example fails it, and the same package with a checked example passes.
> - [x] (`c73702b9a`: `example_rule_levels.rs` reads the level of every manifest as the CLI and the language server do; four Overwatch apps turned the rule on as `info`) **`unexampled-export` is OFF for example apps.** The rule covers only the public interface of packages (manifests with a `[package]` table). An example app, or any project without `[package]`, reports nothing for it: no error, no warning, no information. A test sweeps every app manifest and asserts zero `unexampled-export` findings, in both the CLI and the language server.
> - [ ] **Fix every remaining violation.** Every package gets an example on each export that `--doctests` compiles and runs. No package lowers `unexampled-export` in `[lints]`, and no export is un-exported to dodge the rule. `uitest`, `signal_flow`, `vscode` and `native` are now Osprey Native's to fill. Left on 28 December 2026: `bounded` (39 of 146 exports) and `overwatch` (306), the two names in `UNFILLED` in `example_rule_levels.rs`. Every other package is at `deny`. In `bounded`, 107 examples run under GC and ARC. The other 39: 35 are generated from `interval_math.lean` and `interval_hull.lean`, which stay unchanged while their proofs are under review; `Checker::run` and `Checker::serve` answer standard input, which an example has none of; `Sites::of` and `Effects::violations` do not compile when called from an example ("quarantined field access `kind`", the family of [#661](https://github.com/Nimblesite/osprey/issues/661)), so their examples wait for that fix.

Goal: every exported declaration shows an example that `--doctests` compiles and runs, in one or more flavors, and every tutorial video teaches repository code that still exists. The website shows both. Spec homes: [Documentation Comments](../../specs/language/0026-DocumentationComments.md) and [Documentation Tools](../../specs/tooling/DocumentationTools.md), including its [Tutorial videos](../../specs/tooling/DocumentationTools.md#tutorial-videos) rules.

Each item closes with the test, make target or website check it names. The doctest tests live in `src/toolchain/crates/osprey-cli/tests/cases/doctests.rs`; `src/toolchain/crates/corpus_doctests.sh` runs every package's examples in CI.

## Examples on every export `[DOC-EXPORT-EXAMPLE-REQUIRED]`

- [x] An extension built in a checkout serves the editor with `target/release/osprey` when that is newer than the bundled compiler [EDITOR-VERSIONING-CHECKOUT]. `checkout-compiler.test.ts` opens a package file through the extension's server resolution and gets the current binary's severity. A released extension keeps its matched compiler.

## Examples in several flavors `[DOC-EXAMPLE-FLAVORS]`

The rule is in [Documentation Tools](../../specs/tooling/DocumentationTools.md#flavors-of-an-example-doc-example-flavors): a label that names a flavor picks it in any file, for all five flavors, and twins share one output. One part is left, and it is a breaking change: `osprey` still means the documenting file's flavor, not Default. The canaries document ML and Python files with `osprey` fences (about 260 files of osprey-native, 157 of perception, 29 examples of osprey-examples), so each must relabel them on its `main` before this repository can make the change; the ML ones can do that on the released compiler, the Python ones need a release that knows `osprey-python`.

- [ ] The fence label picks the flavor (`osprey` Default, `osprey-ml` or `ospml` ML, `osprey-python` Python; unlabelled keeps the file's): `docparse.rs` and `DocExample` carry a flavor per fence and the harness runs each example in its own flavor, its `output` fence applying to it alone. Check: `doctests.rs` runs one export's Default, ML and Python examples side by side in an ML package.
- [x] (5ae44d28, `example_flavors.rs`: twins in five flavors in a file of each, and each wrong twin fails with every fence named) Labelled examples that follow one another without an `output` fence between them are twins of one example and must print the same output. Check: a twin pair with differing output fails `doctests.rs`, naming both fences.
- [ ] The exporter writes each twin in a fence labelled with its flavor and the website shows twins as flavor tabs. Check: the Playwright test for `/docs/packages/json/` asserts every function page renders at least one example with its output. The exporter labels and orders them already; the tabs are left. That page moved to the osprey-packages site with the packages, and `navigation.spec.js` holds that it is a 404 here, so the check belongs there or needs a page of this site.
- [ ] Relabel every ML-file example fence labelled `osprey` to `osprey-ml` in the same change, because `osprey` now means Default (a breaking change). Check: `make _check_programs` and the corpus doctest pass stay green.
- [x] (5ae44d28) Move `[DOC-EXAMPLE-FLAVORS]` into 0026 and DocumentationTools with its ID cited in code and tests; WRAPPER-DEPTH, DOCSTRING-CLEAN and EXPORT-EXAMPLE-REQUIRED are there already.

## Video tutorials `[DOC-TUTORIAL-VIDEO-*]`

Enforced by `src/toolchain/website/lib/videos.mjs` and `src/toolchain/website/tests/videos.spec.js`; films are made in the Videos repository and copied in with `make media` (`[MEDIA-VIDEOS-REPO]`).

- [ ] Website tests for `[DOC-TUTORIAL-VIDEO-CODE]` (code-scene share and path labels) and `[DOC-TUTORIAL-VIDEO-FRESH]` (a film whose quoted code drifted fails): `videos.spec.js` cites both IDs. The Videos repository's factory must first publish each film's code scenes (file, line range, start and end time) beside its chapters.
- [ ] (verify) Film scripts in the Videos repository cite `[DOC-TUTORIAL-VIDEO-EXPLAIN]`; nothing in this repository can show it.

## FerroUI `[NATIVE-FERROUI-RETARGET]`

The `rust-ui-framework-without-rust` tutorial teaches the GPUI host through Osprey Native's Painting and Flock. Osprey Native moves every GPUI app to the FerroUI host and owns that engineering ([REPO-SPLIT-NATIVE-APPS]); no new GPUI work is planned.

- [ ] Re-make `rust-ui-framework-without-rust` on the FerroUI host once that lands: the watch page names FerroUI and the run command it shows still exists (`[DOC-TUTORIAL-VIDEO-SOURCE]`). Check: `videos.spec.js` keeps the tutorial listed.
