# Flutter core licensing audit — `OspreyPi1`

Scope: `src/osprey/packages/{flutter, flutter_test, go_router, url_launcher, url_launcher_platform_interface, window_size, plugin_platform_interface}`.
Tree audited: `fe7f9b0cc257ff291037c7e411cb769714de9230` (2026-12-09). Read-only: nothing was edited, created or deleted except this report; no build or test ran. Tools: `git ls-files`, `git hash-object --no-filters`, `git ls-files --eol`, `grep`, `head`, `diff`, `cmp`, `curl` against `raw.githubusercontent.com`, and GitHub's read-only tree/contents API through `gh api` (used in place of the Flutter clone that `make flutter-library-source` expects under `../flutter-upstream`; none exists on this machine).

## Verdict

**No license violation (0 BLOCKER). 13 SHOULD.** Every upstream license text is present and byte-identical to its pinned upstream file; every one of the 827 vendored upstream files is blob-identical to its upstream Git object; every one of the 16 Osprey port files keeps the upstream copyright header; every `osprey.toml` states a correct SPDX expression; every `NOTICE.md` claim checked out; the registry client that publishes these packages ships `LICENSE`, `NOTICE.md` and the whole `LICENSES/` directory automatically, and the VSIX bundles none of this code. The SHOULD items are hygiene: upstream `AUTHORS` files were not kept, three port headers point at the wrong file, the Apache port's change notice is thinner than Apache-2.0 §4(b) asks, `go_router` is the only package published under its bare upstream name, and three READMEs are reproduced in upstream's voice.

## 1. Upstream identification and license texts (checklist 1)

Each local license copy was fetched from GitHub raw at the pinned ref and compared with `diff` (byte-for-byte, LF, trailing newline, no CR). All eight are identical.

| Package | Upstream | Pin | Upstream license path | SPDX | Local copy | Upstream blob | sha256 (first 16) | Result |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| flutter | flutter/flutter | `d3dd271dd42ddc96885bbb1a085665a12dd3a290` | `LICENSE` (repo root; governs `packages/flutter`) | BSD-3-Clause | `LICENSES/Flutter-BSD-3-Clause.txt` | `aea51a336a305bd31e4e50af448679ed0c73b95e` | `a598db94b6290ffb` | **OK** |
| flutter_test | flutter/flutter | `d3dd271dd…` | `packages/flutter/LICENSE` (same blob) | BSD-3-Clause | `LICENSES/Flutter-BSD-3-Clause.txt`, `tests/LICENSE` | `aea51a336a305bd31e4e50af448679ed0c73b95e` | `a598db94b6290ffb` | **OK** |
| go_router | flutter/packages | tag `go_router-v16.3.0` | `packages/go_router/LICENSE` | BSD-3-Clause | `LICENSES/go_router-BSD-3-Clause.txt` | `29b709dac6c7a8ce696d35c375f603afd808d205` | `420f7739f169097f` | **OK** |
| url_launcher | flutter/packages | tag `url_launcher-v6.3.3` | `packages/url_launcher/url_launcher/LICENSE` | BSD-3-Clause | `LICENSES/url_launcher-BSD-3-Clause.txt` | `29b709dac6c7a8ce696d35c375f603afd808d205` | `420f7739f169097f` | **OK** |
| url_launcher_platform_interface | flutter/packages | tag `url_launcher_platform_interface-v2.3.2` | `packages/url_launcher/url_launcher_platform_interface/LICENSE` | BSD-3-Clause | `LICENSE` (root) | `c6823b81eb845db89cee59cbbc7ee0b0b63d86ec` | `89519eca6f7b9529` | **OK** |
| plugin_platform_interface | flutter/packages | tag `plugin_platform_interface-v2.1.8` | `packages/plugin_platform_interface/LICENSE` | BSD-3-Clause | `LICENSE` (root) | `c6823b81eb845db89cee59cbbc7ee0b0b63d86ec` | `89519eca6f7b9529` | **OK** |
| window_size | google/flutter-desktop-embedding | `eb3964990cf19629c89ff8cb4a37640c7b3d5601` | `plugins/window_size/LICENSE` | Apache-2.0 | `LICENSES/window_size-Apache-2.0.txt` | `d645695673349e3947e8e5ae42332d0ac3164cd7` | `cfc7749b96f63bd3` | **OK** |

Two details an auditor can get wrong, recorded here because the repository gets them right:

- flutter/flutter's root `LICENSE` reads `Copyright 2014 The Flutter Authors. All rights reserved.`; flutter/packages' root `LICENSE` at the `go_router-v16.3.0` and `url_launcher-v6.3.3` tags reads `Copyright 2013 The Flutter Authors` (no "All rights reserved."), while at the `url_launcher_platform_interface-v2.3.2` and `plugin_platform_interface-v2.1.8` tags it reads `Copyright 2013 The Flutter Authors. All rights reserved.`. The three local variants each match their own upstream tag exactly, and `src/osprey/packages/license-audit.json` pins the right sha256 for each (`420f7739…` vs `89519eca…`).
- `.gitattributes` pins `src/osprey/packages/*/LICENSE` and `src/osprey/packages/*/LICENSES/*` as `-text`, so no checkout can rewrite them (see finding S-11 for the one file this pattern misses).

`license-audit.json` records the same blobs (`git_blob_sha1`) and sources; each `source` URL was fetched and exists (HTTP 200) with the recorded blob.

## 2. Source retention — BSD-3-Clause (checklist 2)

Clause quoted throughout this section: *"Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer."*

### 2.1 Verbatim vendored trees: every file blob-checked (**OK**)

Method: the upstream Git tree at the pin was read through `git/trees/<sha>?recursive=1` (not truncated for any tree), every local file was hashed with `git hash-object --no-filters` (SHA-1 over the raw bytes, no line-ending filtering), and the two sets were compared by path and by blob.

| Package / directory | Upstream tree at pin | Upstream files | Local files | Local-only | Upstream-only | Content mismatches | Result |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `flutter/lib` (Dart) | `packages/flutter/lib` @ `d3dd271dd` | 695 `.dart` | 695 | 0 | 0 | 0 | **OK** |
| `flutter_test/lib` | `packages/flutter_test/lib` @ `d3dd271dd` | 41 `.dart` | 41 | 0 | 0 | 0 | **OK** |
| `flutter_test/tests/{material,widgets}` | `packages/flutter/test/{material,widgets}` @ `d3dd271dd` | 36 + `LICENSE` | 36 + `LICENSE` (+ `main.dart`) | 1 (`tests/main.dart`, Osprey's runner, no header needed) | 0 | 0 (`tests/LICENSE` = `packages/flutter/LICENSE`, blob `aea51a33…`) | **OK** |
| `go_router/{lib,README.md,pubspec.yaml}` | `packages/go_router` @ `go_router-v16.3.0` | 24 `lib` files (23 `.dart` + `fix_data.yaml`) + 2 | 26 | 0 | 0 | 0 | **OK** |
| `url_launcher/{lib,README.md,pubspec.yaml}` | `packages/url_launcher/url_launcher` @ `url_launcher-v6.3.3` | 9 + 2 | 11 | 0 | 0 | 0 | **OK** |
| `url_launcher_platform_interface/` (whole dir) | `…/url_launcher_platform_interface` @ `…-v2.3.2` | 7 | 7 | 0 | 0 | 0 | **OK** |
| `window_size/{lib,README.md,pubspec.yaml}` | `plugins/window_size` @ `eb396499` | 5 + 2 | 7 | 0 | 0 | 0 | **OK** |
| `plugin_platform_interface/` (whole dir) | `packages/plugin_platform_interface` @ `…-v2.1.8` | 3 | 3 | 0 | 0 | 0 | **OK** |

Total: 827 upstream files reproduced, 827 blob-identical. `flutter/lib` omits the 36 non-Dart files upstream keeps there (`analysis_options.yaml`, `fix_data/**`, three `.frag` shaders, two `README.md`); omitting files carries no obligation, and `flutter/NOTICE.md` only claims the *Dart* source was copied.

### 2.2 Per-file copyright headers on vendored code (**OK**)

Every vendored Dart file keeps upstream's first two lines:

| Tree | First line (all files) |
| --- | --- |
| `flutter/lib` (695), `flutter_test/lib` (41), `flutter_test/tests` (36) | `// Copyright 2014 The Flutter Authors. All rights reserved.` |
| `go_router/lib` (23), `url_launcher/lib` (9) | `// Copyright 2013 The Flutter Authors` |
| `url_launcher_platform_interface/lib` (5), `plugin_platform_interface/lib` (1) | `// Copyright 2013 The Flutter Authors. All rights reserved.` |
| `window_size/lib` (5) | `// Copyright 2019 Google LLC` + full Apache-2.0 boilerplate |

No vendored file carries a second copyright holder further down; the only other "Copyright" text in the trees is the sample licence inside the doc comment of `flutter/lib/src/foundation/licenses.dart` ("Copyright 2016 The Sample Authors"), which is API documentation, not code.

### 2.3 Osprey port files keep the upstream header (**OK**, with S-3, S-8)

All 16 Osprey-authored derivative files open with the upstream copyright line:

| File | Lines | Header | Pointer |
| --- | --- | --- | --- |
| `flutter/src/{cupertino,foundation,gestures,material,painting,rendering,services,widgets}.dart` | 71–1535 | `// Copyright 2014 The Flutter Authors. All rights reserved.` | "…BSD-style license that can be found in the **LICENSES/ directory**" — correct |
| `flutter_test/src/{finders,matchers,flutter_test,test_harness}.dart` | 98–278 | same | "…**LICENSES/ directory**" — correct |
| `go_router/src/go_router.dart`, `go_router/src/path_utils.dart` | 391, 136 | `// Copyright 2013 The Flutter Authors. All rights reserved.` | "…found in the **LICENSE file**" — that file is now the MIT text (S-3) |
| `url_launcher/src/link.dart` | 41 | `// Copyright 2013 The Flutter Authors. All rights reserved.` | "…**LICENSE file**" — MIT text (S-3) |
| `window_size/src/window_size.dart` | 49 | Apache-2.0 boilerplate + `// Copyright 2019 Google LLC` | header itself is the licence (see §3) |

The three files without any header — `flutter/tests/main.dart`, `flutter_test/tests/main.dart`, `go_router/tests/main.dart` — are Osprey's own test runners (first line `// osprey: …`), correctly unencumbered.

Derivation is real, so the BSD notice is required on `src/`: the ports restate upstream API and doc comments (for example `flutter/src/widgets.dart:647` "A box with a specified size, matching Flutter's `SizedBox`", `flutter/src/services.dart:11` "Describes the contrast of a theme or color palette, ported from `dart:ui`", `go_router/src/path_utils.dart:6` "ported from `go_router-16.3.0/lib/src/path_utils.dart`").

### 2.4 Modified-file marking

BSD-3-Clause imposes no duty to mark modified files, so the verbatim trees' untouched headers and the ports' retained headers satisfy it. Apache-2.0 does impose one; see §3.

## 3. Apache-2.0 — `window_size` (checklist 3)

| Clause | Requirement | Evidence | Result |
| --- | --- | --- | --- |
| §4(a) | "You must give any other recipients of the Work or Derivative Works a copy of this License" | `window_size/LICENSES/window_size-Apache-2.0.txt` byte-identical to upstream; every vendored `lib/` file carries the full boilerplate; registry ships `LICENSES/` (§6.2) | **OK** |
| §4(b) | "You must cause any modified files to carry prominent notices stating that You changed the files" | `window_size/lib/**` is unmodified (0 of 5 differ). The only derivative, `src/window_size.dart`, is a new file; line 17 reads `// Ported from flutter-desktop-embedding plugins/window_size/lib/window_size.dart.` — a derivation notice, but not a statement that the code was changed, and it cites the 3-line export barrel instead of the files the code comes from (`lib/src/screen.dart` for `Screen`, `lib/src/window_size_utils.dart` for the setters) | **SHOULD** (S-4) |
| §4(c) | "You must retain, in the Source form of any Derivative Works that You distribute, all copyright, patent, trademark, and attribution notices from the Source form of the Work" | `src/window_size.dart:1-13` keeps `Copyright 2019 Google LLC` and the boilerplate verbatim; upstream has no other attribution notices in these files | **OK** |
| §4(d) | NOTICE file | upstream `plugins/window_size/` has no `NOTICE` (contents API: `.gitignore .metadata LICENSE README.md analysis_options.yaml example lib linux macos pubspec.yaml windows`) | **OK** (not triggered) |
| §4 | "You may add Your own copyright statement to Your modifications" | none added; MIT `LICENSE` at root covers NIMBLESITE's part per `NOTICE.md` | **OK** (see S-8) |
| §6 | Trademarks | `@osprey/window_size` names the origin; no Google marks | **OK** (see §7) |

## 4. AUTHORS and PATENTS files (checklist 4)

BSD-3-Clause's text obliges the redistributor to keep "the above copyright notice, this list of conditions and the following disclaimer" — nothing else — so the omissions below are **SHOULD**, not licence violations. They are nevertheless on this audit's checklist, and each fix is one `curl` away.

| Upstream file | At pin | Blob | Kept locally? | Fix |
| --- | --- | --- | --- | --- |
| flutter/flutter `AUTHORS` (repo root, 150 lines; governs `packages/flutter` and `packages/flutter_test`, which have no `AUTHORS` of their own) | `d3dd271dd` | `bb4526e522dd9a0b8a30e3fcb3a7984cd6f2d03e` | **No** (S-1) | copy byte-for-byte to `src/osprey/packages/flutter/AUTHORS` and `src/osprey/packages/flutter_test/AUTHORS` |
| flutter/flutter `PATENT_GRANT` (repo root, 17 lines: Google's grant *to* recipients; carries no obligation for redistributors) | `d3dd271dd` | — | **No** (S-2) | link it from `flutter/NOTICE.md`; optionally ship it as `LICENSES/Flutter-PATENT_GRANT.txt` with a new `upstreams` entry in `license-audit.json` |
| flutter/packages `packages/go_router/AUTHORS` (8 lines: Google Inc., csells, Hashir Shoaib) | `go_router-v16.3.0` | `7174a736ef5de5a44c7365f2852c9f58ba0aa8db` | **No** (S-1) | copy to `src/osprey/packages/go_router/AUTHORS` |
| flutter/packages `packages/url_launcher/url_launcher/AUTHORS` | `url_launcher-v6.3.3` | `493a0b4ef9c221331dc6b518b947e9e16f1e9ced` | **No** (S-1) | copy to `src/osprey/packages/url_launcher/AUTHORS` |
| flutter/packages `…/url_launcher_platform_interface/AUTHORS` | `…-v2.3.2` | `493a0b4e…` (same text) | **No** (S-1) | copy to `src/osprey/packages/url_launcher_platform_interface/AUTHORS` |
| flutter/packages `packages/plugin_platform_interface/AUTHORS` | `…-v2.1.8` | `493a0b4e…` (same text) | **No** (S-1) | copy to `src/osprey/packages/plugin_platform_interface/AUTHORS` |
| google/flutter-desktop-embedding | `eb396499` | — | ships no `AUTHORS`/`PATENTS`/`NOTICE` | n/a |

No `PATENTS` file exists at any of these pins (flutter/flutter renamed it `PATENT_GRANT`). A root `AUTHORS` is shipped automatically by the registry client (`paths.osp` → `publicationMetadata`, stem `authors`), so S-1 needs no `license-audit.json` change; add `src/osprey/packages/*/AUTHORS -text` to `.gitattributes`.

## 5. Manifests, NOTICE.md, license-audit.json (checklist 5)

| Package | `osprey.toml` `[package]` | `license` | Correct SPDX for the material? | `NOTICE.md` | `license-audit.json` | Result |
| --- | --- | --- | --- | --- | --- | --- |
| flutter | `@osprey/flutter` | `MIT AND BSD-3-Clause` | Yes: `src/` is a BSD derivative with NIMBLESITE additions; `lib/` is pure BSD (over-inclusive for it, which is the safe direction) | accurate: 695/695 blob-identical, pin and commit correct | entry present, blobs/sha256 correct; `applies_to` over-lists `README.md` and `tests`, which are NIMBLESITE's (S-9) | **OK** |
| flutter_test | `@osprey/flutter_test` | `MIT AND BSD-3-Clause` | Yes | accurate: 36/36 tests + `tests/LICENSE` verbatim; `flutter-test-source` target exists | as above (S-9) | **OK** |
| go_router | **`go_router`** (unscoped; S-5) | `MIT AND BSD-3-Clause` | Yes | accurate (26/26 verbatim, 16.3.0) | present, correct | **OK** |
| url_launcher | `@osprey/url_launcher` | `MIT AND BSD-3-Clause` | Yes | accurate (11/11 verbatim, 6.3.3) | present, correct | **OK** |
| window_size | `@osprey/window_size` | `MIT AND Apache-2.0` | Yes | accurate (7/7 verbatim, 0.1.0, "Copyright 2019 Google LLC") | present, correct | **OK** |
| url_launcher_platform_interface | none (never published; `publish-packages.yml` refuses a directory without `osprey.toml`) | — | root `LICENSE` is the upstream BSD text, which is the whole of what this directory is | **absent** — no record of which tag the 7 files came from (S-12) | not listed (consistent: the verifier enumerates `*/osprey.toml`) | **OK** |
| plugin_platform_interface | none | — | as above | **absent** (S-12) | not listed | **OK** |

`make package-checks` runs `scripts/packages/verify-package-licenses.mjs` in CI (`ci.yml` "Package licence bundles intact" + its regression tests), which pins the MIT text's digest, the SPDX line, the `LICENSES/` inventory and the attribution credits in every `NOTICE.md`.

Root `LICENSE` displacement (all five published packages): upstream's `LICENSE` is replaced at that path by NIMBLESITE's MIT text and the upstream text lives in `LICENSES/`. This is compliant — the notice, conditions and disclaimer are retained in the distribution, and no clause names a filename — provided `LICENSES/` travels with the package, which §6.2 confirms. The cost is that every verbatim file's header ("…can be found in the LICENSE file") now resolves to the MIT text; each `NOTICE.md` carries the redirect sentence ("where an upstream file header refers to the LICENSE file, it means that file"), and `flutter/src` and `flutter_test/src` already say "LICENSES/ directory" instead. The three BSD port files that still say "LICENSE file" are S-3.

## 6. How the material ships (checklist 6)

### 6.1 VSIX — **OK**

- `.github/workflows/release.yml:590-592` fails the release if the VSIX contains `osprey-pkg`, `osprey-registry`, `package-workspace.wasm` or `registry/`; `src/toolchain/vscode-extension/client/src/local-registry.ts:1-6` states "The VSIX bundles no packages".
- `scripts/ci/workbench-bundle.sh` builds only `@osprey/workbench` (Osprey Native's) and copies that package's `LICENSES/` into the staged app (`scripts/ci/workbench-bundle.sh:68`) — the right pattern, none of this audit's packages involved.
- `scripts/ci/package-sources.sh` stages `native graphics json vscode uitest` only.
- The compiler embeds none of this source: the only `include_str!` of a Flutter file is in a Rust *test* crate (`src/toolchain/crates/osprey-project/tests/dart_subclass.rs:502`), which is not shipped.
- The extension ships its own MIT `LICENSE` (`.vscodeignore:65`); nothing under `extension/bin/` derives from Flutter.

### 6.2 Registry (`publish-packages.yml` → `Nimblesite/osprey-packages/.github/actions/release@ab44d667…` "v0.3.0", and `scripts/ci/local-registry.sh` for CI) — **OK**

The action runs `osprey-pkg publish --project src/osprey/packages/<name>`. What the client packs was read from the pinned release's source (`v0.3.0`, `src/manager/core/src/paths.osp` and `release_files.osp`), matching the normative `[PACKAGE-LICENSE-DISTRIBUTION]` in that repository's `docs/specs/ecosystem/PackageManagement.md:463`:

- `publicationMetadata(path)` ships `osprey.toml`, any root `LICENSE`/`LICENCE`/`COPYING` (with ``, `.txt`, `.md`), any root `AUTHORS`, any root `NOTICE`/`NOTICES`/`THIRD_PARTY_NOTICES` (with ``, `.txt`, `.md`), and **every path under `licenses/`** (`licenseDocument` → `startsWith("licenses/")`), case-insensitively.
- `ReleaseFiles::shipped` adds every file under `source_roots`, plus `python_sources`/`typescript_sources`/assets (none here), minus generated caches.

So each published release carries exactly what BSD-3 clause 1 and Apache §4(a) need:

| Published package | Ships | Does not ship | Notice carried |
| --- | --- | --- | --- |
| `@osprey/flutter` | `osprey.toml`, `src/**` (8 port files), `LICENSE` (MIT), `NOTICE.md`, `LICENSES/Flutter-BSD-3-Clause.txt` | `lib/` (695 BSD files), `README.md`, `tests/` | BSD copyright + conditions + disclaimer ✔ |
| `@osprey/flutter_test` | `osprey.toml`, `src/**` (4 port files), `LICENSE`, `NOTICE.md`, `LICENSES/Flutter-BSD-3-Clause.txt` | `lib/`, `tests/`, `README.md` | ✔ |
| `go_router` | `osprey.toml`, `src/**` (2), `LICENSE`, `NOTICE.md`, `LICENSES/go_router-BSD-3-Clause.txt` | `lib/`, `README.md`, `pubspec.yaml`, `tests/` | ✔ |
| `@osprey/url_launcher` | `osprey.toml`, `src/link.dart`, `LICENSE`, `NOTICE.md`, `LICENSES/url_launcher-BSD-3-Clause.txt` | `lib/`, `README.md`, `pubspec.yaml` | ✔ |
| `@osprey/window_size` | `osprey.toml`, `src/window_size.dart`, `LICENSE`, `NOTICE.md`, `LICENSES/window_size-Apache-2.0.txt` | `lib/`, `README.md`, `pubspec.yaml` | Apache licence + retained header ✔ |

Because `README.md` is not shipped, the three verbatim upstream READMEs (S-6) are a git-tree concern only. `dart_sources` is not consulted by `shipped`; harmless here because every listed Dart source lies under `src/` — except `flutter_test`'s and `go_router`'s `../flutter/src/...` roots, which cannot be shipped from another package's directory (a packaging matter, not a licence one).

### 6.3 Compiled derivatives — **OK**

No binary distributed from this repository (release archives, Homebrew/Scoop, VSIX) contains code from these packages; the `flutter_*` examples are built only in CI. `NOTICE.md` in each package tells application authors who redistribute compiled derivatives to reproduce the notices, which is the correct placement of BSD-3 clause 2 ("Redistributions in binary form must reproduce the above copyright notice … in the documentation and/or other materials provided with the distribution").

## 7. Trademark (checklist 7)

Governing texts: BSD-3 clause 3 — *"Neither the name of Google Inc. nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission."*; Apache-2.0 §6; and flutter.dev/brand (fetched 2026-12-09): *"Do not use the Flutter mark or any variant of the Flutter mark in conjunction with the overall name of your application, product, service, or website … [it] should never be used in-product or in a way that implies that Flutter is endorsing or has built the product."*

- No logo, wordmark or font asset exists in scope (`git ls-files` filtered for `ttf|otf|woff|png|svg|ico|jpg|gif|webp|bin|wasm|so|dylib|a`: none). **OK**
- "Flutter", "Dart", "Material", "Cupertino" appear only as references to the upstream framework (`@osprey/flutter`, "Dart flavor", `Material` module, `keywords = ["ui","flutter","dart"]`); every `NOTICE.md` ends with "Upstream project names provide acknowledgement and imply no endorsement." **OK**
- `go_router/osprey.toml:2` publishes under the bare upstream product name `go_router` while its own `NOTICE.md` is titled `@osprey/go_router` and the workflow's job is literally "Publish @osprey/${{ matrix.package }}". The other four packages are `@osprey/*`. Publishing an Osprey port under the Flutter team's exact package name is the one use in scope that a reader could take for the official package. **SHOULD** (S-5)
- Three READMEs speak in upstream's voice (pub.dev badges, platform tables, "Package PRs" links to `flutter/packages`); `window_size/README.md` ticks macOS/Windows/Linux support while `src/window_size.dart` is no-op stubs (`final _ = title;`). **SHOULD** (S-6)

## 8. Sampling log

Full-population blob verification (§2.1) is stronger than a sample, but the requested curl-based sample was also run against `raw.githubusercontent.com` with `cmp`, spread over every subdirectory (flutter: all 13 barrels plus `animation cupertino foundation gestures material painting physics rendering scheduler semantics services widgets widget_previews`):

| Package | Population | Blob-verified identical | curl + `cmp` identical |
| --- | --- | --- | --- |
| flutter | 704 Dart (695 verbatim + 8 port + 1 runner) | 695/695 | 43 |
| flutter_test | 82 Dart + `tests/LICENSE` | 41 + 36 + 1 | 12 (`lib`) + 12 (`tests`, incl. `LICENSE`) |
| go_router | 26 Dart + `fix_data.yaml` + `README.md` + `pubspec.yaml` | 26/26 | 15 |
| url_launcher | 10 Dart + `README.md` + `pubspec.yaml` | 11/11 | 11 (whole population) |
| url_launcher_platform_interface | 5 Dart + `LICENSE` + `pubspec.yaml` | 7/7 | 7 (whole population; fewer than 10 exist) |
| window_size | 6 Dart + `README.md` + `pubspec.yaml` | 7/7 | 7 (whole population; fewer than 10 exist) |
| plugin_platform_interface | 1 Dart + `LICENSE` + `pubspec.yaml` | 3/3 | 3 (whole population; fewer than 10 exist) |

Port-file headers: 16/16 read and compared with the upstream header form (§2.3). License texts: 8/8 fetched and diffed (§1).

## 9. Findings register

Severity: **BLOCKER** = licence violation; **SHOULD** = best practice or accuracy; **OK** = verified compliant.

### OK

| ID | Finding |
| --- | --- |
| O-1 | All 8 upstream license copies are byte-identical to their pinned upstream files, including the two distinct flutter/packages `LICENSE` variants (§1). |
| O-2 | 827/827 vendored upstream files are blob-identical (SHA-1 over raw bytes) to the pinned trees; no local additions inside any vendored `lib/` (§2.1). |
| O-3 | Every vendored Dart file keeps upstream's copyright header; no second copyright holder anywhere in the trees (§2.2). |
| O-4 | Every one of the 16 Osprey port files opens with the upstream copyright line (§2.3). |
| O-5 | Apache-2.0 §4(a), §4(c), §4(d), §6 satisfied for `window_size` (§3). |
| O-6 | All five `osprey.toml` `license` fields are correct SPDX expressions for the material; `license-audit.json` agrees and CI enforces it (§5). |
| O-7 | Every `NOTICE.md` statement checked against the trees is true (pins, versions, copyright holders, "reproduced unchanged"). |
| O-8 | The VSIX bundles none of this code; the release workflow asserts it (§6.1). |
| O-9 | The pinned registry client ships `LICENSE`, `NOTICE.md` and the whole `LICENSES/` directory with every release (§6.2). |
| O-10 | No distributed binary contains this code; NOTICE files place the clause-2 duty correctly on application authors (§6.3). |
| O-11 | No Flutter/Dart marks or assets are used; names are nominative (§7). |

### SHOULD

| ID | Severity | File(s) | Requirement | Exact fix |
| --- | --- | --- | --- | --- |
| S-1 | SHOULD | `flutter/`, `flutter_test/`, `go_router/`, `url_launcher/`, `url_launcher_platform_interface/`, `plugin_platform_interface/` (missing `AUTHORS`) | Checklist 4: upstream-shipped `AUTHORS` files must be kept (not a BSD-3 clause; recorded because the licence's clause 3 refers to "its contributors") | Copy the six files listed in §4 byte-for-byte to `<package>/AUTHORS`; add `src/osprey/packages/*/AUTHORS -text` to `.gitattributes`. No `license-audit.json` change is needed; the registry client ships a root `AUTHORS` automatically. |
| S-2 | SHOULD (low) | `flutter/NOTICE.md` | Checklist 4 (`PATENT_GRANT`) | Add one line: "Google's patent grant for this implementation is flutter/flutter `PATENT_GRANT` at `d3dd271dd` (https://github.com/flutter/flutter/blob/d3dd271dd42ddc96885bbb1a085665a12dd3a290/PATENT_GRANT)." To ship it, add `LICENSES/Flutter-PATENT_GRANT.txt` plus an `upstreams` entry (`file`, `sha256`, `source`, `basis`, `applies_to: ["lib","src"]`, `notice_attribution: ["Google"]`). |
| S-3 | SHOULD | `go_router/src/go_router.dart:2`, `go_router/src/path_utils.dart:2`, `url_launcher/src/link.dart:2` | BSD-3 clause 1 is met by the package, but the header's pointer ("…found in the LICENSE file") resolves to the MIT `LICENSE`, not the BSD text | Replace line 2 in each with `// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.` (the wording `flutter/src/*.dart:2` already uses). These files are Osprey's, so no "verbatim" property is lost. |
| S-4 | SHOULD | `window_size/src/window_size.dart:17` | Apache-2.0 §4(b): "You must cause any modified files to carry prominent notices stating that You changed the files" | Replace line 17 with: `// Modified by NIMBLESITE PTY LTD, Australia (c) 2026: ported from flutter-desktop-embedding plugins/window_size/lib/src/screen.dart and lib/src/window_size_utils.dart to Osprey's Dart flavor; every setter below is a no-op stub. Original code Copyright 2019 Google LLC, Apache-2.0.` (states the change, cites the real source files, adds the §4-permitted own copyright statement). |
| S-5 | SHOULD | `go_router/osprey.toml:2` | §7 trademark hygiene; consistency with `NOTICE.md` ("# @osprey/go_router") and the publish job name "Publish @osprey/<package>" | Change to `name = "@osprey/go_router"`. Dart import URIs use the leaf name (`package:go_router/...`, as `@osprey/flutter` is imported as `package:flutter/...`), so no import changes. |
| S-6 | SHOULD | `go_router/README.md`, `url_launcher/README.md`, `window_size/README.md` | §7 (upstream voice implies the official package); accuracy: `window_size/README.md` claims macOS/Windows/Linux resizing that `src/window_size.dart` stubs, and links `../README.md`, which does not exist here | Prepend to each an Osprey preface: "# @osprey/<name>: Osprey port of <upstream> <version>; only `src/` is implemented; see NOTICE.md. The upstream README follows verbatim under <BSD-3-Clause|Apache-2.0>." Then adjust the three `NOTICE.md` sentences from "`README.md` … reproduced unchanged" to "the upstream README follows the preface unchanged", and keep `README.md` in `applies_to`. |
| S-7 | SHOULD | `flutter/README.md` | Discoverability of the notices (flutter_test's README already links its NOTICE) | Add `## License` with: "MIT for Osprey's contributions (LICENSE); the vendored and ported Flutter code is BSD-3-Clause, Copyright 2014 The Flutter Authors (LICENSES/Flutter-BSD-3-Clause.txt); see NOTICE.md." |
| S-8 | SHOULD (low) | the 16 port files in §2.3 | Makes the `MIT AND BSD-3-Clause` / `MIT AND Apache-2.0` split legible per file; Apache §4 permits "Your own copyright statement to Your modifications" | Add under the header: `// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).` |
| S-9 | SHOULD (accuracy) | `src/osprey/packages/license-audit.json` entries `flutter` and `flutter_test` (`applies_to`) | The audit claims the BSD notice applies to `README.md` (and, for `flutter`, `tests`), but `flutter/README.md`, `flutter_test/README.md` and `flutter/tests/` are NIMBLESITE's own files | Remove `README.md` from both entries and `tests` from `flutter`; leave go_router/url_launcher/window_size unchanged (their READMEs are upstream). |
| S-10 | SHOULD | `src/osprey/packages/Makefile:65-90` (`flutter-test-source`, `flutter-library-source`); `ci.yml` | NOTICE.md's "copied byte for byte" claim is only verified by two dev-only targets that need a local Flutter clone; CI's `package-checks` checks licence files, not the vendored bytes, so a silent edit of `lib/` would make the NOTICE false | Add a CI step that verifies all 827 blobs against the pinned tree without a clone (GitHub `git/trees/<commit>:…?recursive=1` + `git hash-object --no-filters`, as this audit did), or `git fetch --depth=1 https://github.com/flutter/flutter d3dd271dd…` then `make -C src/osprey/packages flutter-library-source flutter-test-source`. Also mention `flutter-library-source` in `flutter/NOTICE.md` and `flutter_test/NOTICE.md`, and say the clone path is `FLUTTER_UPSTREAM` (default `../flutter-upstream`), not "next to the Osprey checkout". |
| S-11 | SHOULD (tiny) | `.gitattributes:18` | The rule "Byte-pinned upstream license text retains its original line endings" covers `src/osprey/packages/*/LICENSE` but not `src/osprey/packages/flutter_test/tests/LICENSE` (`git ls-files --eol` shows `attr/`, `text: unspecified`) | Add `src/osprey/packages/flutter_test/tests/LICENSE -text`. |
| S-12 | SHOULD | `url_launcher_platform_interface/`, `plugin_platform_interface/` | Checklist 1/5: nothing records which upstream tag these 10 verbatim files came from, so nobody can re-verify them | Add a 4-line `NOTICE.md` to each: "Verbatim copy of flutter/packages `packages/url_launcher/url_launcher_platform_interface` at tag `url_launcher_platform_interface-v2.3.2` (7 files, blob-identical), BSD-3-Clause, see LICENSE. Porting reference for `@osprey/url_launcher`; not published." (and `packages/plugin_platform_interface` at `plugin_platform_interface-v2.1.8`, 3 files). Do not add them to `license-audit.json`: the verifier requires that list to equal the directories that own an `osprey.toml`. |
| S-13 | SHOULD (low) | `flutter/src/services.dart:11-15` (`enum Brightness`, "ported from `dart:ui`") | BSD-3 clause 1: that enum's source (`engine/src/flutter/lib/ui/window.dart:1071-1072` at `d3dd271dd`, blob `a0427d76fcb8b88e0e442fd4641314f641721c7a`) is governed by `engine/src/flutter/LICENSE`, which reads `Copyright 2013 The Flutter Authors. All rights reserved.` (blob `c6823b81…`), a notice the package does not carry. The expression taken is a doc-comment phrase and two enum value names — almost certainly not protectable, hence SHOULD | Either (a) add `flutter/LICENSES/Flutter-Engine-BSD-3-Clause.txt` (byte copy of `engine/src/flutter/LICENSE` at `d3dd271dd`) with a second `upstreams` entry for `flutter`, or (b) reword lines 11-12 to "Names mirror `dart:ui`'s `Brightness`; no engine source is copied." No other engine doc line (≥30 chars) from `painting.dart`, `geometry.dart`, `window.dart` appears verbatim in `flutter/src`. |

No BLOCKER was found. The one conditional: should a future client drop `LICENSES/` or `NOTICE.md` from the release set, or a package move its port out of `src/` without `source_roots` following, the published `src/` would carry BSD/Apache headers with no licence text beside them and become a BLOCKER at once; `verify-package-licenses.mjs` would not catch that, so the release-set rule in `osprey-packages` is the control to watch.

## 10. Verdict per package

| Package | License text | Verbatim trees | Port headers | Manifest SPDX | NOTICE / audit | Ships with notices | Trademark | Verdict |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `flutter` | OK | OK (695/695) | OK (8/8) | OK | OK (S-9) | OK (registry + NOTICE); VSIX n/a | OK | **PASS** — 0 BLOCKER, S-1 S-2 S-7 S-8 S-9 S-10 S-13 |
| `flutter_test` | OK (3 copies) | OK (41 + 36 + LICENSE) | OK (4/4) | OK | OK (S-9) | OK | OK | **PASS** — 0 BLOCKER, S-1 S-8 S-9 S-10 S-11 |
| `go_router` | OK | OK (26/26) | OK (2/2; pointer S-3) | OK (name S-5) | OK | OK | SHOULD (bare `go_router` name, S-5; README S-6) | **PASS** — 0 BLOCKER, S-1 S-3 S-5 S-6 S-8 |
| `url_launcher` | OK | OK (11/11) | OK (1/1; pointer S-3) | OK | OK | OK | OK (README S-6) | **PASS** — 0 BLOCKER, S-1 S-3 S-6 S-8 |
| `url_launcher_platform_interface` | OK (root `LICENSE`) | OK (7/7) | n/a (no port) | n/a (not published) | SHOULD (no provenance note, S-12) | n/a (git tree only; `LICENSE` beside the files) | OK | **PASS** — 0 BLOCKER, S-1 S-12 |
| `window_size` | OK (Apache-2.0) | OK (7/7) | OK header; §4(b) notice thin (S-4) | OK | OK | OK (registry ships Apache text) | OK (README S-6) | **PASS** — 0 BLOCKER, S-1 S-4 S-6 S-8 |
| `plugin_platform_interface` | OK (root `LICENSE`) | OK (3/3) | n/a | n/a | SHOULD (S-12) | n/a (git tree only) | OK | **PASS** — 0 BLOCKER, S-1 S-12 |

No example app was in scope (`flutter_counter`, `flutter_calculator`, `flutter_stopwatch`, `flutter_todo`, `bookstore` depend on these packages but belong to other auditors' scopes).

### Out-of-scope observations (not licence matters, recorded so they are not lost)

- `flutter_test/osprey.toml` and `go_router/osprey.toml` declare `source_roots`/`dart_sources` under `../flutter/src`. The registry's path grammar rejects `..` segments (`path.dot-segment`) and `ReleaseFiles::shipped` only matches paths under a root, so those sources cannot ride in either release; whether `publish` then fails or publishes without them was not determined here.
- `flutter/osprey.toml` lists six `dart_sources` while `source_roots = ["src"]` ships eight files; `src/cupertino.dart` and `src/services.dart` are shipped but not listed.
- `window_size/src/window_size.dart` implements every operation as a no-op and `getCurrentScreen()` as a fixed 1280×800 screen; the package's `summary` ("Desktop window sizing utilities") does not say so.
