# The proof workbench in the VS Code extension [WORKBENCH-VSIX-BUNDLE]

Contract: [Editor integration, `[EDITOR-VSIX-WORKBENCH]`](../specs/tooling/EditorIntegration.md#workbench-in-the-vsix-editor-vsix-workbench) · [spec 0055 `[PROOF-WORKBENCH]`](../specs/language/0055-ProofKernelAndLeanBridge.md#proof-workbench-proof-workbench) · Native's [spec 0051 `[WORKBENCH-VSIX]`](https://github.com/Nimblesite/osprey-native/blob/main/docs/specs/applications/0051-ProofWorkbench.md) · [repo split](repo-split.md).

Goal: **Osprey: Open Workbench** works again in the released VSIX, opens `.lean` files, and this repository holds no workbench code.

## Why

v0.37.0 (#482) moved the workbench to Osprey Native, then deleted everything that put it in VS Code: the command, the bundle, its VSIX gates, the pinned-source release step and 19 webview E2E tests that landed in no repository. Osprey Native has no VS Code extension, so the workbench has had no VS Code host since. ci.yml, release.yml and `scripts/ci/test-release-gate.py` now fail any VSIX that carries it. That breaks [REPO-SPLIT-NATIVE-APPS]: a test that lands nowhere is a deleted test.

## Who owns what [WORKBENCH-VSIX-OWNER]

| Osprey Native owns | This repository owns |
|---|---|
| The workbench: Osprey source, lessons, assets, the proof-asset stager | The bundling scripts: fetch the workbench at a pinned version, compile it with this compiler, stage it into `bin/<platform>/`, verify it, package it |
| Every workbench test, including its VS Code journeys | The packaging gates and their tests: the VSIX carries the exact, complete bundle |
| The VS Code host manifest: command, title, panel, stylesheet, symbols, granted capabilities | The generic native-app panel host it opens in (`osprey-ui`: session, WASI runner, renderer, panel), shared with the package workspace |
| Releasing it, ideally as the registry package `@osprey/workbench` | One `contributes.commands` entry in `package.json`, because VS Code reads commands only from the manifest |

No file here is workbench code: no Osprey source, lesson, asset, workbench test, or TypeScript that names the workbench. Native's sources are fetched into gitignored `target/` at bundle time and never laid over `src/`.

## Why the VSIX compiles it here [WORKBENCH-VSIX-ABI]

The extension's renderer and the workbench's `workbench.wasm` meet at the native ABI generated here from `src/toolchain/schemas/native.td`. Native's CI builds against ospreylang's last tag, so a prebuilt Native artifact can trail the extension's ABI. The bundle therefore compiles Native's source with the same compiler the VSIX ships.

## Delivery

### Stage 1: pinned Native source [WORKBENCH-VSIX-SOURCE]

- [ ] `scripts/ci/native-source.sh`: fetch Native at a pinned commit into `target/native-source/` (git checks the content against the id), pull only the workbench's LFS objects, copy in what it builds on from this repository (the proof kernel sources and `@osprey/json`), and build there. Nothing is laid over `src/`. Acceptance: after `make _vsix_bundle`, `git status --ignored src/` shows no workbench path.
- [ ] `scripts/make/extension.mk`: `target/workbench.wasm` builds from `target/native-source/`; `_vsix_bundle` stages `workbench.wasm`, the lessons, the assets, the staged proof exports and the logo; `_vsix_verify` and `_vsix_package` require them. Acceptance: `make _vsix_package` produces a VSIX holding `bin/<platform>/workbench.wasm` and `workbench/lessons/catalogue.json`.
- [ ] Release: `release.yml` builds `workbench.wasm` once on Linux and stages the bundle into every platform VSIX; `scripts/ci/test-release-gate.py` requires the pinned fetch and fails a release whose VSIX lacks the bundle; ci.yml's VSIX check flips the same way. Acceptance: the release gate test passes and fails on a VSIX without `workbench.wasm`.

### Stage 2: the registry package [WORKBENCH-VSIX-PACKAGE]

- [ ] Native: publish the workbench as `@osprey/workbench` through its `registry-release.yml`. Blockers: its source roots reach into ospreylang's proof kernel (not a package; publish it as `@osprey/proof-kernel` from `src/osprey/packages/`) and Native's host-kit entry, and the registry takes source packages with `Utf8Text`, `Json` and `Png` files only, so its fonts, films and JPEG stills need registry support or another signed carrier.
- [ ] Here: `native-source.sh` gives way to a pinned `@osprey/workbench` release fetched with `osprey-pkg`, digest-checked, and compiled with this compiler ([WORKBENCH-VSIX-ABI]). Acceptance: the release workflow has no git fetch of Native.

### Opening it [WORKBENCH-VSIX-LAUNCH]

- [ ] Native ships a VS Code host manifest in the bundle (`vscode-host.json`: command id, title, panel view, loading text, stylesheet, symbols, granted capabilities).
- [ ] The extension's generic launcher reads each bundled manifest and opens the app through `registerNativePanel`, granting only the capabilities it lists. The bounded local capabilities (`read-texts`, `store-read`, `store-write`, `choose-file`, `save-file`) are generic [UI-EFFECTS] host capabilities. A packaging gate requires every bundled command to be declared in `package.json`, and every declared command to be bundled. Acceptance: the installed-VSIX test runs **Osprey: Open Workbench** and sees one reused panel.

### Opening `.lean` files [WORKBENCH-VSIX-LEAN]

- [ ] Native: `Document` opens `.lean` text and `Lean` checks it ([WORKBENCH-DOCUMENT], [WORKBENCH-CHECK] in [the proof plan](proof-kernel-lean-bridge-and-mathlib.md#proof-workbench-and-lessons-workbench-aim)); neither exists today.
- [ ] The manifest declares the file types it opens; the launcher contributes **Open in Workbench** for them and passes the chosen file through `osprey_app_argument`, granting a bounded read of that one file. Acceptance: the installed VSIX opens `AndSwap.lean` in the workbench and shows `Checked`.

### Tests land somewhere [WORKBENCH-VSIX-TESTS]

- [ ] Native's required CI runs the 19 webview journeys v0.37.0 deleted (`workbench-browser.test.ts` at `301c764b5~1`) against an extension built from ospreylang `main`.
- [ ] Here: the bundle-completeness tests (`native-assets.test.ts`), the live-frame check (`verify-package-workspace.mjs`) and the installed-VSIX tests prove the exact bundle ships and opens; the launcher's capability tests stay with the launcher.

### Docs [WORKBENCH-VSIX-DOCS]

- [ ] AGENTS.md, spec 0055, [EDITOR-VSIX-WORKBENCH], the repo-split plan and Native's spec 0051 say the same thing: Native owns the workbench; the VSIX only bundles it.
- [ ] The website and the extension README say **Osprey: Open Workbench** only once the released VSIX passes its installed test.
