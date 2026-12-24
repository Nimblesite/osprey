# Packages

Osprey's libraries live here, in every flavor, under the same manifest, publishing and coverage rules. The package manager lives in [Osprey Packages](https://packages.ospreylang.dev/), `native` in [Osprey Native](https://ospreynative.dev/), `synth` in [Perception](https://perceptionsynth.studio/), the Flutter port in [flosprey](https://github.com/Nimblesite/flosprey) and the AI and machine-learning packages (`torch`, `transformers`, `numpy` and the rest) in [osprey-ai](https://github.com/Nimblesite/osprey-ai).

## Mathematical sources

The [math](math/README.md) package uses Lean sources. For it the toolchain generates Osprey modules under `.osprey/math/`, and the coverage gate counts them as package code. [Math to code](../../../docs/specs/tooling/MathToCode.md) describes that workflow.

## Licensing and provenance audit

Reviewed on 25 October 2026. Each package carries the normal MIT grant from **NIMBLESITE PTY LTD, Australia**. The packages reimplement selected APIs and behavior in Osprey; they do not bundle, link or redistribute the corresponding Python packages. An API reference, oracle output or the word “port” does not by itself import an upstream license.

Each package's `NOTICE.md` acknowledges the original repositories and comparison releases. Upstream license copies are retained only for the specific reused implementation or derived data identified below. The original authors retain ownership of that material; the Nimblesite MIT grant does not reassign it.

| Package | Original API/behavior reference | Specifically retained third-party material |
| --- | --- | --- |
| [bounded](bounded/NOTICE.md) | Original Osprey interval discipline ([Nimblesite/perception](https://github.com/Nimblesite/perception) cross-module design) | None identified; MIT Osprey implementation |
| [chromecast](chromecast/NOTICE.md) | A project-owned CPython CAST v2 sender script | None identified; MIT Osprey implementation |
| [jinja2](jinja2/NOTICE.md) | Pallets Jinja 3.1.6 | None identified; MIT Osprey implementation |
| [math](math/NOTICE.md) | Mathlib definitions at commit `1ccd71f8`, restated over `Float` | The restated definitions in `src/*.lean`, each quoting its Mathlib source line, under Apache-2.0 |
| [native](https://github.com/Nimblesite/osprey-native/blob/main/src/osprey/packages/native/NOTICE.md) | Original Osprey framework | MIT |
| [overwatch](overwatch/NOTICE.md) | Original Osprey vector-indexed overfitting hunter (CLI, MCP, LSP) | None identified; MIT Osprey implementation |
| [synth](https://github.com/Nimblesite/perception/blob/main/src/synth/NOTICE.md) | Original Osprey synthesis library extracted from Prism | MIT |
| [re](re/NOTICE.md) | CPython 3.12.13 re behavior | Derived Unicode property/case tables in `src/tables.py` |
| [testing](testing/NOTICE.md) | NumPy closeness-comparison formula | None identified; MIT Osprey assertions |
| [xdsl](xdsl/NOTICE.md) | xDSL commit `efd7a0e7` MLIR generic-form parser | Lexer, attribute and operation parsers in `src/*.py` ported from Apache-2.0 WITH LLVM-exception xDSL |

## Why the remaining license texts are present

The `re` Unicode tables are generated from character data and match Unicode 15.0.0. Their data notice applies to those tables, not to the independently expressed matching engine. CPython's `unicodedata` version does not identify the tables' Unicode version.

No BSD/Apache/Python license is assigned solely because Jinja, CPython or another package supplied an API or test oracle. Ordinary output from a program is not automatically a copy of its implementation. Future source or data incorporation needs its own review.

## Evidence and limits

[source-audit.json](source-audit.json) records the reference comparisons for the packages that remain here (`jinja2`, `re` and `testing`); the comparisons for the AI packages moved to osprey-ai with them. Token matches are candidates for inspection, not proof that a port is a derivative work. This audit does not assert clean-room authorship from the absence of matches.

The exact historical commit used while writing every implementation was not recorded. Comparison versions are reference versions, not asserted derivation commits. This bounded technical review is not a legal opinion or a guarantee against unidentified copying. No identified license prohibits the specific reuse retained here when its stated conditions are met.

On 6 November 2026 a README and notice review found that `fastapi` adapts BSD-3-Clause Starlette code under an `MIT` expression; `license-audit.json` now records it. Every package README names its original project, that project's license and its authors.

[license-audit.json](license-audit.json) separates informational `references` from specifically retained `upstreams`. Every retained item names the actual files, evidence basis, source and SHA-256 of its required notice. Whole upstream NOTICE collections and unrelated bundled dependency licenses are not included. Identical standard text within a package is stored once.

## Package distribution and checks

The publisher keeps each package's legal files with its source; [Osprey Packages](https://packages.ospreylang.dev/) documents and tests that.

Run `node scripts/packages/verify-package-licenses.mjs` from the repository root. It checks Nimblesite's MIT grant, the reviewed metadata, evidence for retained material and only the modification/data notices required for that material. It rejects unreviewed license files. This also runs under `make lint` and `make ci`.

`node --test scripts/packages/test-package-licenses.mjs` checks the reviewed bundles, required original attribution, unnecessary upstream license copies and the distinction between libraries and manager tooling; expect five passing tests.
