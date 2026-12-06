# Native host distribution [REPO-SPLIT]

Settled 2026-12-04 by osprey, osprey-native, Perception and osprey-packages (all acknowledged).

## Model

- **Host binaries** ship only as Nimblesite/osprey-native GitHub Release kits: `kits.json` sha256 per archive, cosign-signed `SHA256SUMS` and build provenance. The `osprey-native` launcher ships through Homebrew and Scoop. No registry or repository ever carries a host binary [REPO-NO-ARTIFACTS].
- **The registry** (packages-api.ospreylang.dev) carries Osprey source packages only [PACKAGE-SCOPE]. Each package binds its own source repository: `@osprey/native` binds osprey-native; `@osprey/graphics`, `json`, `signal_flow` and `uitest` bind this repository at their subdirectory.
- **Compatibility:** a kit is built for one compiler's frame layout. Each kit's manifest records that compiler version and the launcher refuses a mismatch by name; Native v0.2.0 adds the version to `kits.json` so the refusal happens before download.
- **Consumers** (Perception, packages) use the released compiler and launcher, each pinned by version and SHA-256 checked before unpacking. They never use source overlays or source builds.
- **Packages ship only through the registry [REPO-SPLIT-DISTRIBUTION].** No Osprey package (`.osp`/`.ospml` source) ships inside the compiler tarball, the VSIX, a host kit, a GitHub Release asset, Homebrew or Scoop. Those channels carry only artifacts holding non-Osprey binaries: the compiler, the launcher and host kits. The release already enforces this for the VSIX; the compiler tarball carries no packages from v0.36.0 on. v0.34.0's tarballs bundled `osprey-pkg` and `registry/@osprey/*`: that channel is banned and those assets are superseded, so pin v0.37.0 or later. osprey-native deletes its `packages` kit in its next release ([NATIVE-DISTRIBUTION], osprey-native 41b1d435).

## Ospreylang actions

- [ ] `scripts/ci/native-source.sh` takes Native's released web kit (version + `kits.json` digest) instead of a source archive. CI canaries keep laying Native main to test the new compiler [REPO-SPLIT-CANARY].
- [ ] Publish `@osprey/graphics`, `json`, `signal_flow` and `uitest` to the registry. A package admin who administers this repository creates each package under `@osprey` and binds it [PACKAGE-HOSTED-ROUTES-CONSOLE-PACKAGES]. Releases need two of three reviewers [PACKAGE-HOSTED-PUBLISH-FLOW].
- [x] Release assets for osprey-packages (#481), non-Osprey files only: `wasi-shim.mjs`, and the `ir_lean` translator with its Lean model. The native-host `entry.ospml` and `slices.ospml` are Osprey source, so they ship in `@osprey/native` on the registry. Shipped in v0.37.1 and verified against its archives (see #481).

## Publishing ospreylang's packages [PACKAGE-HOSTED-PUBLISH-CI]

1. **User (package admin, passkey):** create each `@osprey/<name>` and bind it to Nimblesite/osprey, branch `main`, subdirectory `src/osprey/packages/<name>` (`POST P/repository-bindings`).
2. **User:** sign a workflow grant per package naming `.github/workflows/publish-packages.yml` and `refs/heads/main` [PACKAGE-HOSTED-PUBLISH-CI-GRANT].
3. **Ospreylang:** `publish-packages.yml` runs on push to main (never on pull requests), with `id-token: write`. It runs one `Nimblesite/osprey-packages/.github/actions/release` step per package, with `project: src/osprey/packages/<name>` and `osprey-pkg-version: v0.2.1` or later.
4. **Reviewers:** two of three approve each `@osprey` release; the scanner then publishes it.
