# The proof workbench in the VS Code extension [WORKBENCH-VSIX-BUNDLE]

Contract: [Editor integration, `[EDITOR-VSIX-WORKBENCH]`](../specs/tooling/EditorIntegration.md#workbench-in-the-vsix-editor-vsix-workbench) · [spec 0055 `[PROOF-WORKBENCH]`](../specs/language/0055-ProofKernelAndLeanBridge.md#proof-workbench-proof-workbench) · Native's [spec 0051 `[WORKBENCH-VSIX]`](https://github.com/Nimblesite/osprey-native/blob/main/docs/specs/applications/0051-ProofWorkbench.md) · [repo split](repo-split.md).

Goal: **Osprey: Open Workbench** works again in the released VSIX, opens `.lean` files, and this repository holds no workbench code.

## Why

v0.37.0 (#482) moved the workbench to Osprey Native, then deleted everything that put it in VS Code: the command, the bundle, its VSIX gates and 19 webview E2E tests that landed in no repository. Osprey Native has no VS Code extension, so the workbench has had no VS Code host since. ci.yml, release.yml and `scripts/ci/test-release-gate.py` now fail any VSIX that carries it. That breaks [REPO-SPLIT-NATIVE-APPS]: a test that lands nowhere is a deleted test.

## Who owns what [WORKBENCH-VSIX-OWNER]

| Osprey Native owns | This repository owns |
|---|---|
| The workbench: Osprey source, lessons, assets, the proof-asset stager | Picking up one pinned, deployed workbench release and staging it into `bin/<platform>/apps/workbench/` |
| Deploying it ([WORKBENCH-VSIX-DEPLOY]) | The packaging gates and their tests: the VSIX carries the exact, complete, verified bundle |
| Every workbench test, including its VS Code journeys | The generic native-app panel host it opens in (`osprey-ui`: session, WASI runner, renderer, panel), shared with the package workspace |
| The VS Code host manifest: command, title, panel, stylesheet, symbols, granted capabilities | One `contributes.commands` entry in `package.json`, because VS Code reads commands only from the manifest |

No file here is workbench code: no Osprey source, lesson, asset, workbench test, or TypeScript that names the workbench. The VSIX takes the workbench only from a deployed release.

## Deploy [WORKBENCH-VSIX-DEPLOY]

Native deploys the workbench, and the VSIX picks it up at a pinned version, never a moving one. The pin is one file, `scripts/ci/workbench-release`.

1. **Native's release bundle (superseded fallback) [WORKBENCH-VSIX-DEPLOY-RELEASE].** Native v0.6.0 attached `osprey-workbench-any.tar.gz` with cosign-signed `SHA256SUMS` as the initial bridge while the package registry route was being brought up.
2. **Package registry, live now [WORKBENCH-VSIX-DEPLOY-PACKAGE].** `@osprey/workbench` `e1.r1` is published on the official registry from Native's `src/osprey/packages/workbench` on `main` (the workbench sources, the proof kernel's 20 modules under `kernel/` in namespace `proof`, and every runtime asset). Each release waits for the user's passkey approval at `/approvals/`; the agent that runs the release iMessages the user the link ([USER-ACTION-IMESSAGE]). The package ships no native host entry, and this repository holds no Native host code: `scripts/ci/workbench-bundle.sh` takes the entry from Osprey Native's pinned launcher (`osprey-native v0.7.1`, `osprey-native new <name> --host none`, which writes `host/entry.ospml` and `host/slices.ospml`, [NATIVE-KIT-TEMPLATE]). `scripts/ci/workbench/manifest.toml` and `scripts/ci/workbench/osprey.lock` pin `@osprey/workbench` and every transitive dependency by digest; pinned `osprey-pkg v0.9.3` fetches them and `osprey-pkg build --release` compiles them with the compiler the VSIX ships, so `workbench.wasm` is always on the extension's native ABI ([WORKBENCH-VSIX-ABI]). The release builds it once on Linux (`osprey-apps` artifact) and every VSIX leg bundles that build.

### Native ABI [WORKBENCH-VSIX-ABI]

The extension's renderer and `workbench.wasm` meet at the native ABI generated here from `src/toolchain/schemas/native.td`. With the fallback, packaging refuses a bundle whose ABI digest differs from the extension's. Native builds against ospreylang's last tag, so an ABI change here needs Native to redeploy against it before the next release can bundle the workbench. The registry route avoids that ordering because the VSIX compiles the package itself.

## Delivery

### Deploy it [WORKBENCH-VSIX-DEPLOY-WORK]

- [x] Native: release bundle on every osprey-native release (osprey-native#36, v0.6.0), with cosign-signed `SHA256SUMS`.
- [x] osprey-packages: the registry accepts WOFF2, TTF, MP4, JPEG, SVG, CSS and VTT assets (osprey-pkg v0.8.0).
- [x] User: `@osprey/workbench` created on the registry.
- [x] Native: `src/osprey/packages/workbench` on `main` with the kernel under `kernel/`, and `workbench` in `registry-release.yml` (osprey-native#37, #39); release `e1.r1` authorized (run 47823303164).
- [x] User: approve `@osprey/workbench` `e1.r1` at `/approvals/` (live on the registry as `sha256:eab9628554929d032367977ffb28daa29d3a84d2b66f2a108f84991225475e89`; osprey-packages#196 raised `/source` download memory to 2Gi).
- [x] Native: launcher release `v0.7.1` (osprey-native#43) whose `osprey-native new <name> --host none` writes `host/entry.ospml` and `host/slices.ospml` with no kit fetch and no compiler check; builds `workbench.wasm` with this repository's compiler.
- [x] Native: `*.lean` in the package's `vscode-host.json` as an **Open in Workbench** option (osprey-native#37); the VSIX gets it with the registry pickup.

### Pick it up [WORKBENCH-VSIX-PICKUP]

- [x] One bundling script (`scripts/ci/workbench-bundle.sh`) fetches the pinned release ([WORKBENCH-VSIX-DEPLOY]), checks it, compiles it if it is a source package, and stages it into `bin/<platform>/apps/workbench/`. The pin lives in one file, `scripts/ci/workbench-release`. Acceptance: `make _vsix_package` produces a VSIX holding `bin/<platform>/apps/workbench/workbench.wasm` and `workbench/lessons/catalogue.json`, and leaves no workbench file outside `target/` and `bin/`.
- [x] `_vsix_verify` and `_vsix_package` require the bundle; packaging refuses a missing, added, changed, empty or LFS-pointer file against the digests in the release's `bundle.json`, a `workbench.wasm` without the native-boundary exports, missing `explorer/context` menu patterns for `opens.files`, and an ABI mismatch. Installed-VSIX tests run the live first-frame check.
- [x] `release.yml` stages the pinned bundle into every platform VSIX. ci.yml's VSIX check and `scripts/ci/test-release-gate.py` switch from forbidding the workbench to requiring it. Acceptance: the release gate test passes and fails on a VSIX without `workbench.wasm`.

- [x] Pin Native's first deployed release (v0.6.0, osprey-native#36) in `scripts/ci/workbench-release`; its digest matches the release's cosign-signed `SHA256SUMS`. The installed VSIX opens **Osprey: Open Workbench** in one reused panel.
- [x] Switch the pickup to the registry ([WORKBENCH-VSIX-DEPLOY-PACKAGE]): `scripts/ci/workbench-release` pins `osprey-pkg v0.9.3` and `osprey-native v0.7.1` by their releases' `SHA256SUMS`, `scripts/ci/workbench/manifest.toml` + `osprey.lock` pin `@osprey/workbench e1.r1`, `release.yml` builds it once on Linux (`osprey-apps` artifact) for every VSIX, and `package.json` offers **Open in Workbench** for `.lean` in Explorer and Editor context menus.

### Opening it [WORKBENCH-VSIX-LAUNCH]

- [x] Native ships a VS Code host manifest in the bundle (`vscode-host.json`: command id, title, panel view, loading text, stylesheet, symbols, `opens.files`, granted capabilities).
- [x] The extension's generic launcher reads each bundled manifest and opens the app through `registerNativePanel`, granting only the capabilities it lists. The bounded local capabilities (`read-texts`, `store-read`, `store-write`, `choose-file` with bounded slice delivery, `save-file`) are generic [UI-EFFECTS] host capabilities. A packaging gate requires every bundled command and `opens.files` pattern to be declared in `package.json`, and every declared command to be bundled. Acceptance: the installed-VSIX test runs **Osprey: Open Workbench** and sees one reused panel.

### Opening `.lean` files [WORKBENCH-VSIX-LEAN]

- [ ] Native: `Document` opens `.lean` text and `Lean` checks it ([WORKBENCH-DOCUMENT], [WORKBENCH-CHECK] in [the proof plan](proof-kernel-lean-bridge-and-mathlib.md#proof-workbench-and-lessons-workbench-aim)); neither exists today.
- [ ] The manifest declares the file types it opens; the launcher contributes **Open in Workbench** for them and passes the chosen file through `osprey_app_argument`, granting a bounded read of that one file (done here and verified against `AndSwap.lean` in the installed-VSIX test; showing `Checked` waits on Native's `[WORKBENCH-CHECK]` above).

### Tests land somewhere [WORKBENCH-VSIX-TESTS]

- [ ] Native's required CI runs the 19 webview journeys v0.37.0 deleted (`workbench-browser.test.ts` at `301c764b5~1`) against an extension built from ospreylang `main`.
- [x] Here: the bundle-completeness and file-menu tests (`native-assets.test.ts`), the local-capability tests (`native-local-capabilities.test.ts`), and the installed-VSIX tests (`test/installed/packages.test.ts`: live first frame, `--open AndSwap.lean`, panel open/reuse/close) prove the exact bundle ships and opens.

### Docs [WORKBENCH-VSIX-DOCS]

- [x] AGENTS.md, spec 0055, [EDITOR-VSIX-WORKBENCH], the repo-split plan and Native's spec 0051 say the same thing: Native owns the workbench; the VSIX only bundles it.
- [ ] The website and the extension README say **Osprey: Open Workbench** only once the released VSIX passes its installed test.
