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

Native deploys the workbench, and the VSIX picks it up at a pinned version, never a moving one.

1. **Package registry, preferred [WORKBENCH-VSIX-DEPLOY-PACKAGE].** Native publishes `@osprey/workbench` through its `registry-release.yml`. The bundling script fetches the pinned release with `osprey-pkg`, which checks the registry's digest and signatures. Registry packages are source, so the bundle compiles it with the compiler the VSIX ships, which keeps `workbench.wasm` on the extension's native ABI ([WORKBENCH-VSIX-ABI]).
2. **Homebrew and Scoop, fallback [WORKBENCH-VSIX-DEPLOY-RELEASE].** If the registry cannot carry it, Native's release ships a prebuilt `osprey-workbench-<version>` bundle through the channel its kits already use: a GitHub Release with cosign-signed `SHA256SUMS`, its Homebrew tap and its Scoop bucket. The bundle holds `workbench.wasm`, the lessons, the assets, the staged proof exports, the VS Code host manifest and the digest of the native ABI it was built against. The bundling script fetches the pinned release asset and checks its digest and signature.

### Native ABI [WORKBENCH-VSIX-ABI]

The extension's renderer and `workbench.wasm` meet at the native ABI generated here from `src/toolchain/schemas/native.td`. With the fallback, packaging refuses a bundle whose ABI digest differs from the extension's. Native builds against ospreylang's last tag, so an ABI change here needs Native to redeploy against it before the next release can bundle the workbench. The registry route avoids that ordering because the VSIX compiles the package itself.

## Delivery

### Deploy it [WORKBENCH-VSIX-DEPLOY-WORK]

- [ ] Native: package everything the workbench builds on, the proof kernel included. Today the workbench reaches the kernel's sources in this repository by relative path (`src/osprey/examples/proof/kernel/src`). This repository builds no package for the workbench.
- [ ] osprey-packages: accept the workbench's WOFF2 and TTF fonts, MP4 films and JPEG stills. The registry takes only `Utf8Text`, `Json` and `Png` files today. Otherwise those assets fall to the fallback channel.
- [ ] Native: `@osprey/workbench`, with dependencies on `@osprey/native`, `@osprey/graphics`, `@osprey/json`, `@osprey/vscode` and its packaged proof kernel instead of relative source roots, released through `registry-release.yml`. Acceptance: `osprey-pkg` fetches a pinned release into an empty folder and `osprey build --target=wasm32` succeeds there.
- [ ] Fallback, only if the registry route is blocked: Native's `release.yml` publishes the prebuilt bundle with its ABI digest to its GitHub Release, Homebrew tap and Scoop bucket. Acceptance: `brew install` and `scoop install` lay the same signed bundle.

### Pick it up [WORKBENCH-VSIX-PICKUP]

- [x] One bundling script (`scripts/ci/workbench-bundle.sh`) fetches the pinned release ([WORKBENCH-VSIX-DEPLOY]), checks it, compiles it if it is a source package, and stages it into `bin/<platform>/apps/workbench/`. The pin lives in one file, `scripts/ci/workbench-release`. Acceptance: `make _vsix_package` produces a VSIX holding `bin/<platform>/apps/workbench/workbench.wasm` and `workbench/lessons/catalogue.json`, and leaves no workbench file outside `target/` and `bin/`.
- [x] `_vsix_verify` and `_vsix_package` require the bundle; packaging refuses a missing, added, changed, empty or LFS-pointer file against the digests in the release's `bundle.json`, a `workbench.wasm` without the native-boundary exports, and an ABI mismatch. A first-frame check is still open.
- [x] `release.yml` stages the pinned bundle into every platform VSIX. ci.yml's VSIX check and `scripts/ci/test-release-gate.py` switch from forbidding the workbench to requiring it. Acceptance: the release gate test passes and fails on a VSIX without `workbench.wasm`.

- [x] Pin Native's first deployed release (v0.6.0, osprey-native#36) in `scripts/ci/workbench-release`; its digest matches the release's cosign-signed `SHA256SUMS`. The installed VSIX opens **Osprey: Open Workbench** in one reused panel.
- [ ] Switch the pin to the registry's `@osprey/workbench` release digest once it is published ([WORKBENCH-VSIX-DEPLOY-PACKAGE]); Native ships the proof kernel inside that package.

### Opening it [WORKBENCH-VSIX-LAUNCH]

- [ ] Native ships a VS Code host manifest in the bundle (`vscode-host.json`: command id, title, panel view, loading text, stylesheet, symbols, granted capabilities).
- [x] The extension's generic launcher reads each bundled manifest and opens the app through `registerNativePanel`, granting only the capabilities it lists. The bounded local capabilities (`read-texts`, `store-read`, `store-write`, `choose-file`, `save-file`) are generic [UI-EFFECTS] host capabilities. A packaging gate requires every bundled command to be declared in `package.json`, and every declared command to be bundled. Acceptance: the installed-VSIX test runs **Osprey: Open Workbench** and sees one reused panel.

### Opening `.lean` files [WORKBENCH-VSIX-LEAN]

- [ ] Native: `Document` opens `.lean` text and `Lean` checks it ([WORKBENCH-DOCUMENT], [WORKBENCH-CHECK] in [the proof plan](proof-kernel-lean-bridge-and-mathlib.md#proof-workbench-and-lessons-workbench-aim)); neither exists today.
- [ ] The manifest declares the file types it opens; the launcher contributes **Open in Workbench** for them and passes the chosen file through `osprey_app_argument`, granting a bounded read of that one file. Acceptance: the installed VSIX opens `AndSwap.lean` in the workbench and shows `Checked`.

### Tests land somewhere [WORKBENCH-VSIX-TESTS]

- [ ] Native's required CI runs the 19 webview journeys v0.37.0 deleted (`workbench-browser.test.ts` at `301c764b5~1`) against an extension built from ospreylang `main`.
- [ ] Here: the bundle-completeness tests (`native-assets.test.ts`), the live-frame check (`verify-package-workspace.mjs`) and the installed-VSIX tests prove the exact bundle ships and opens; the launcher's capability tests stay with the launcher.

### Docs [WORKBENCH-VSIX-DOCS]

- [ ] AGENTS.md, spec 0055, [EDITOR-VSIX-WORKBENCH], the repo-split plan and Native's spec 0051 say the same thing: Native owns the workbench; the VSIX only bundles it.
- [ ] The website and the extension README say **Osprey: Open Workbench** only once the released VSIX passes its installed test.
