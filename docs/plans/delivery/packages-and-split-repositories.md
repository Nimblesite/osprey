# Packages and split repositories

**Open issues:** [#561](https://github.com/Nimblesite/osprey/issues/561) split repositories out of CI · [#501](https://github.com/Nimblesite/osprey/issues/501) release the proof batch checker and a parse-tree export · [#370](https://github.com/Nimblesite/osprey/issues/370) synth suite fails outside the repo root · [#528](https://github.com/Nimblesite/osprey/issues/528) `Canvases::roomy` clamps spare room at 0 · [#426](https://github.com/Nimblesite/osprey/issues/426) Prism FerroUI host delays audio-control moves · [#695](https://github.com/Nimblesite/osprey/issues/695) verify downstream FerroUI `756c8a3d` (FerroUI #2386) C ABI kits + gallery scroll test · [#1036](https://github.com/Nimblesite/osprey/issues/1036) Perception's canaries wait for a type discipline in 87 modules · [#837](https://github.com/Nimblesite/osprey/issues/837) `@osprey/bounded` and `@osprey/dependent` cannot be installed · [#877](https://github.com/Nimblesite/osprey/issues/877) a library cannot refuse a literal argument at compile time · [#878](https://github.com/Nimblesite/osprey/issues/878) prove that every package publishes through GitHub Actions · [#799](https://github.com/Nimblesite/osprey/issues/799) no way to depend on a native C library the system does not package · [#895](https://github.com/Nimblesite/osprey/issues/895) ship the in-browser compiler as a release asset · [#1047](https://github.com/Nimblesite/osprey/issues/1047) `asks.ts` capabilities table blocks removing product-specific capabilities · [#1043](https://github.com/Nimblesite/osprey/issues/1043) the issue graph links another repository's `#N` to this one's · [#1059](https://github.com/Nimblesite/osprey/issues/1059) `gradlew` pins an old Gradle

Contract: [Repository Split](../../specs/ecosystem/RepoSplit.md) ([REPO-SPLIT], [REPO-SPLIT-CANARY], [PACKAGE-HOSTED-PUBLISH-CI]), [the workbench in the VSIX](../../specs/tooling/EditorIntegration.md#workbench-in-the-vsix-editor-vsix-workbench) ([EDITOR-VSIX-WORKBENCH]) and [Issue Graph](../../specs/ecosystem/IssueGraph.md).

Goal: ospreylang CI again proves that every compiler change still builds Osprey Native, Perception and the package manager; the released VSIX opens the proof workbench; and every package under `src/osprey/packages/` is live on the registry.

## 🔌 Restore the circuit breaker ([#561](https://github.com/Nimblesite/osprey/issues/561), critical) — do this first

The error model shipped in v0.41.0, so the split repositories can now migrate. Until they do, no canary runs, no workbench is bundled and **Open Workbench** is withdrawn. Fix each repository on its own `main` first ([REPO-SPLIT-BREAKS]).

- [ ] Migrate Osprey Native, Perception and osprey-packages to the v0.41.0 error model on each repository's `main`: `Error { message }` patterns, no `handle Arith`, and every host arm that can diverge declared. Packages `0bddb30` still used the old `Error` forms in its CLI and Perception `c33e4ef` used them plus direct `Arith` handlers in its Studio closure.
- [ ] Verify host totality before migrating the Native launcher: the pinned launcher's `Slices.fetch` callback is rejected inside a handler and accepted with `![]`.
- [ ] Publish and pin the migrated Native dependencies, `@osprey/workbench` and the launcher (`scripts/ci/workbench-release`, `scripts/ci/workbench/osprey.lock`), then run the locked VSIX build and the installed-workbench tests.
- [ ] Put back what `fd7aa0177` and `ccfb3bf33` removed: the workbench build, the downstream canaries, the package-manager fixtures, four Rust tests, the Native-source component renderer and capability checks and the original registry integration. Rerun the original smoke journeys on Linux, macOS and Windows.
- [x] The four Rust tests run in CI again, in their own job that lays Native, the package manager and Perception (`test-downstream-rust`, `make _test_rust_downstream`; `f8a36511`). The job fails unless all four report `ok`.
- [x] The package manager has its own split canary ([REPO-SPLIT-CANARY-PACKAGES]): its client and registry server build with this compiler and 367 of its tests run under GC and ARC, where two smoke journeys ran before (#561).
- [ ] Return the Native-dependent Tally program to the shared program gate (excluded in `572258671`) once CI pins compatible Native and Graphics packages; rerun both original Tally gates. In the fixture, use `try` around `Views::shared`, return the original status on success and a nonzero status on arithmetic failure.
- [ ] Bump each split repo's `osprey-version` to the first release without the moved files, so its workspace stops carrying ospreylang's old copies; Perception then names `Nimblesite/osprey-packages` in `requires` again for `bytes.osp` and `sha256.osp`, read keyless now that it is public

## Split repository leftovers [REPO-SPLIT]

- [ ] FerroUI: log the owner's bug in its repository, and upgrade if that brings no regression. Look first whether [osprey-native's plans](https://github.com/Nimblesite/osprey-native/blob/main/docs/plans/README.md) link it.
- [ ] Perception reads `signal_flow`, `graphics` and `uitest` from osprey-native (`scripts/osprey-packages.sh` fetches them from ospreylang's tag today) before its `osprey-version` passes the release that drops them
- [ ] Make every example depend on a released `@osprey/native`
- [ ] Osprey Native's CI runs the GPUI apps' smoke, self-tests and Windows windows, and its website takes the GPUI blog posts and the `rust-ui-framework-without-rust` tutorial, which ospreylang then deletes
- [ ] Osprey Native's CI runs the journeys ospreylang dropped: iOS Inbox, Tally and Talon Bank, the Workbench memory soak, the Osprey Agent UI, the Android host (Inbox, Tally, Talon Bank and lint), and WinUI Signal Flow, Casting, Studio, Agent and the probe
- [ ] Make Light Orchestra's phone controller a Perception Studio controller, with Studio holding its capabilities
- [ ] Bump `osprey-ai` and `flosprey`'s `osprey-version` past the release that drops the moved files from this repository; move any remaining `tensor_backends.test.osp` / `targets/llms` links in `apps.md` once `osprey-ai` hosts them

## Workbench in the VSIX [EDITOR-VSIX-WORKBENCH]

- [ ] Native: `Document` opens `.lean` text and `Lean` checks it ([WORKBENCH-DOCUMENT], [WORKBENCH-CHECK] in [the proof plan](../proofs/proof-kernel-lean-bridge-and-mathlib.md#proof-workbench-and-lessons-workbench-aim)); neither exists today.
- [ ] The manifest declares the file types it opens; the launcher contributes **Open in Workbench** for them and passes the chosen file through `osprey_app_argument`, granting a bounded read of that one file (done here and verified against `AndSwap.lean` in the installed-VSIX test; showing `Checked` waits on Native's `[WORKBENCH-CHECK]` above).
- [ ] Native's required CI runs the 19 webview journeys v0.37.0 deleted (`workbench-browser.test.ts` at `301c764b5~1`) against an extension built from ospreylang `main`.
- [ ] The website and the extension README say **Osprey: Open Workbench** only once the released VSIX passes its installed test.

## Publish every package [PACKAGE-HOSTED-PUBLISH-CI]

The registry served nine `@osprey` packages on 2026-12-14 (`graphics`, `json`, `native`, `osc`, `signal-flow`, `synth`, `uitest`, `vscode`, `workbench`), and v0.41.0 went green with none of its 32 changed packages live. The steps that need the user's passkey are in [the spec](../../specs/ecosystem/RepoSplit.md#publishing-this-repositorys-packages-package-hosted-publish-ci).

- [x] Update `scripts/ferroui-capi-version`, `src/osprey/packages/license-audit.json`, and `@osprey/ferroui` generated bindings to FerroUI `d58c44f311285a674aa3acda20966910704cd133` (all 916 C functions; has the FerroUI #2386 browser focus scroll fix) ([#695](https://github.com/Nimblesite/osprey/issues/695)).
- [x] A tag release publishes every package changed since its own last publish and goes red unless each is live; a `smoke` job proves brew, scoop, the tarball, Marketplace, Open VSX, the website and the web compiler from their public endpoints ([#579](https://github.com/Nimblesite/osprey/pull/579), `d98111302`; v0.41.1 smoke all green).
- [x] `issue_graph` depends on `@osprey/json` and `@osprey/jinja2` instead of reaching into their sources (`d98111302`, #580).
- [ ] `@osprey/ir-lean` (`e1.r1` live) and `@osprey/prop` need their `publish-packages.yml` (`refs/heads/main`, env `registry-release`) workflow grants on the registry (`@osprey/ferroui` `e1.r7` live on v0.46.0). `issue_graph` is an internal site-generation tool held in `src/osprey/packages/unpublished.txt` and never publishes.
- [ ] Republish `@osprey/chromecast` with the first release that has #951: `mediaRender` answers `Result<string, string>` from `46526f3f`, and `mediaUnrender` answers `Result<int, string>` from the commit that says so here, so the published copy does not compile with that release. Check: `scripts/ci/package-live.sh` sees the new version and a program that depends on it builds with the released compiler.
- [ ] Every publishable package under `src/osprey/packages/` (not in `unpublished.txt`) is created, bound and granted on the registry, and `scripts/ci/package-live.sh` sees its newest release after a push to `main`. `@osprey` releases need no approval.

## Issue graph package [ISSUE-GRAPH]

- [x] Decided: the suite stays out of pull-request CI, because the tool is internal and every site deploy runs it ([ISSUE-GRAPH-CI](../../specs/ecosystem/IssueGraph.md#where-it-runs-issue-graph-ci), `f9687caac`). Run `make -C src/osprey/packages issue-graph-test` after changing it (2026-12-15: golden identical under GC and ARC, 110 doctests pass).
- [ ] Emit `graph.tdbin` beside `graph.json` once Osprey has a tdbin codec.
- [ ] Prove the layout's integer geometry (no overlapping nodes within a group) with the proof kernel.
