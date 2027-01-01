# Repository Split [REPO-SPLIT]

The package manager, Perception, Osprey Native, the AI and LLM work and the Flutter port live in their own repositories. This page is the contract between them and this repository. Open work: [the packages and split repositories plan](../../plans/delivery/packages-and-split-repositories.md).

## Answers

| Question | Answer |
|---|---|
| Split now? | **Yes, all five: done.** |
| How many now? | **6: the Package manager ([Nimblesite/osprey-packages](https://packages.ospreylang.dev/)), Perception ([Nimblesite/perception](https://perceptionsynth.studio/)), Osprey Native ([Nimblesite/osprey-native](https://ospreynative.dev/)), Osprey AI ([Nimblesite/osprey-ai](https://github.com/Nimblesite/osprey-ai)) Osprey Flutter ([Nimblesite/flosprey](https://github.com/Nimblesite/flosprey)) and Osprey Examples ([Nimblesite/osprey-examples](https://github.com/Nimblesite/osprey-examples)).** All are public. Native split before its gate ([REPO-SPLIT-NATIVE-GATE]) by the owner's decision. |
| Submodules? | **No.** Only CI tests read the split repos: `make downstream` clones each one's `main` and lays its files over this checkout at their original, gitignored paths ([REPO-SPLIT-MAIN]). Nothing else here depends on them. |

### Goals [REPO-SPLIT-GOALS]

1. **Cut the repo's size.** At over 600k lines of code, it has become unwieldy.
2. **Give each product its own identity:** its own repo, messaging, website and release.
3. **Cut CI time.** Ospreylang CI takes too long. Each product's full suite moves out, and only its canaries ([REPO-SPLIT-CANARY]) stay.

Measured with `git ls-files | xargs cat | wc -l`, the moved code is: Perception about **171k lines** (including `synth_vst`), the manager about **42k**, and Native about **11k**. Splitting the two large products now delivers about 95% of the size reduction available from all three.

### Why split the manager and Perception now [REPO-SPLIT-WHY-NOW]

- **Nothing depends on them.** No crate, host or example imports `src/osprey/packages/manager` (161 MB) or `src/osprey/examples/daw` (64 MB). They only use the compiler and the stdlib packages, so moving them out breaks nothing above them.
- **They deploy on their own.** The manager ships to Supabase and GCP. Perception ships as a VST3, a DAW and device images. Neither release has to wait for the compiler's release.
- **Less CI spend.** Today every ospreylang PR runs `build-registry-hosted` plus `test-registry-gc/arc/hosted`, and the full DAW suites on every platform. After the split, ospreylang runs only the canaries ([REPO-SPLIT-CANARY]).

### Native's gate, overridden [REPO-SPLIT-NATIVE-GATE]

Native is small (about 11k lines), so splitting it now would barely cut the repo's size or CI time. Its tests would still run here, because every app example uses it. Native is also not a leaf. **19 example apps** load `../../packages/native/...` through `source_roots`, and **15 files** in `src/toolchain/crates` and `src/toolchain/hosts` (GPUI, WinUI, Swift, Android, FerroUI) depend on it. Splitting it now would turn every app example and host into a cross-repo change. Native splits when all three of these hold:

1. Every example depends on `@osprey/native` from the registry (`[dependencies]`), not on a relative `source_roots` path.
2. The compiler-side Native code is generated from `src/toolchain/schemas/native.td` and is the only interface the hosts link against.
3. The Perception split has run for 4 weeks without a cross-repo red build on `main`.

The owner split Native before these held. So the apps, hosts and tests here that use Native read it from Native's `main`, laid over this checkout by `make downstream`: every CI job that builds or tests them lays it first. The compiler-side ABI stays here: `src/toolchain/schemas/native.td` generates `src/toolchain/compiler/runtime/native_abi.h`. The proof workbench, `@osprey/signal_flow`, `uitest`, `vscode`, `graphics` and the CMS editor moved to Native ([REPO-SPLIT-NATIVE-APPS]); this repository holds no workbench code, and the VSIX bundles Native's deployed `@osprey/workbench` package ([EDITOR-VSIX-WORKBENCH](../tooling/EditorIntegration.md#workbench-in-the-vsix-editor-vsix-workbench)).

### Why CI tests clone main, not submodules [REPO-SPLIT-MAIN]

- **No path changes.** Each split repo keeps every file at the path it had here. `make downstream` (`scripts/ci/downstream.sh`) lays those files over this checkout from each repo's `main`. The paths are gitignored, so the apps' `src/toolchain/hosts/kit/app` host entry and the compiler-side tests resolve as before.
- **Tests read main.** There is no pins file. Every CI run tests the compiler against each split repo's `main`, so a split repo's change is checked against the compiler at once, and nothing in ospreylang needs a bump.
- **Only tests depend on them.** The build, the releases, the VSIX and the website read nothing from a split repo. Only the canaries, the compiler-side tests, the extension's package tests, the FFT proof and the Windows Prism self-test lay them.
- **No dependency cycle.** Each split repo pins ospreylang by **release tag** in `osprey-version`. Its `scripts/workspace.sh` checks that tag out and lays the repo over it, the reverse of `make downstream`, so its recipes run unchanged. Perception hashes with the package manager's `bytes.osp` and `sha256.osp`, which its `osprey-version` tag (v0.33.0) still carries, so neither split repo reads the other.
- **No keys.** No deploy key, token or secret reads a split repo: all five repos are public, so every checkout is a plain one.

## Repos [REPO-SPLIT-REPOS]

Each repo keeps its history (`git filter-repo --path`), its own CI and its own GitHub Pages site. The specs, designs and messaging docs stay here and link to the product sites.

| Repo | Moved in | Make targets | Website |
|---|---|---|---|
| `Nimblesite/osprey-packages` | `src/osprey/packages/manager/`, `src/toolchain/schemas/package-registry.td`, `src/toolchain/hosts/web/src/registry-{form,catalog}.mjs`, `scripts/ci/ci-registry-contract-tests.mjs`, the registry scripts in `scripts/packages/` | `scripts/make/osprey-packages.mk` | <https://packages.ospreylang.dev/> (the registry site, `registry-pages`) |
| `Nimblesite/perception` | `src/osprey/examples/daw/`, `src/toolchain/hosts/synth_vst/` (FerroUI, an Osprey Native package and the preferred renderer, moved to `Nimblesite/osprey-native`), `scripts/make/daw-{profile,video}.sh`, `scripts/make/daw-playback-rate.mjs`, `src/toolchain/targets/macos/tests/prism-icon.sh` | `scripts/make/perception.mk` | <https://perceptionsynth.studio/> (`daw/website`) |
| `Nimblesite/osprey-native` | `src/osprey/packages/{native,ferroui_native}/`, `src/toolchain/osprey-native-website/`, `src/toolchain/hosts/{ferroui,winui,swift,android,web}/` | `scripts/make/osprey-native.mk` | <https://ospreynative.dev/> (`osprey-native-website`) |
| `Nimblesite/osprey-ai` | `src/osprey/packages/{torch,transformers,tokenizers,tiktoken,safetensors,gguf,faiss,sklearn,scipy,numpy,einops,micrograd,flash_attn,sacrebleu,rouge_score,pydantic_ai}/`, `src/osprey/examples/{llms,python/ports}/`, LLM specs & plan | `Makefile` in `osprey-ai` | <https://github.com/Nimblesite/osprey-ai> |
| `Nimblesite/flosprey` | `src/osprey/packages/{flutter,flutter_test,go_router,collection,logging,meta,url_launcher,url_launcher_platform_interface,window_size,adaptive_breakpoints,adaptive_navigation,plugin_platform_interface,test}/`, `src/osprey/examples/{bookstore,flutter_*}/`, mobile/Impeller scripts & plan | `Makefile` in `flosprey` | <https://github.com/Nimblesite/flosprey> |
| `Nimblesite/osprey-examples` | `src/osprey/examples/{cleanarch_todo,cms,graphics,handlers,ios,talon/backend,statefulhttp,tui,tensor_backends,projects,profiling}/`, `scripts/ast-compare/` and `docs/designs/ast-comparison/` (as `src/osprey/examples/ast_map/`), the Clean Architecture and Git CMS specs. `db_postgres` and `websocketserver` were deleted: neither taught anything the others do not | `Makefile` in `osprey-examples` | <https://github.com/Nimblesite/osprey-examples> |

`@osprey/ferroui` (FerroUI's own Osprey bindings), `scripts/ferroui-bindings.py`, `scripts/fetch-ferroui-capi.sh` and `scripts/ferroui-capi-version` moved back here ([FERROUI-RAW], #523): ospreylang tests the wrapper (`make ferroui-test`), and publishes only that Osprey package to the registry. It never vendors or ships FerroUI's C ABI: `libferroui_capi` is built from FerroUI's own source at the pin. Osprey Native takes the package at `scripts/osprey-version`. `@osprey/signal_flow` stays here as a standard package; `@osprey/synth` moved to Perception (`src/synth`, c20ce2c9e). The package manager is osprey-packages' to ship: neither the releases nor the VSIX carry `osprey-pkg`, `osprey-registry` or the package workspace. The extension reads them from `osprey.packages.frontendPath`, `osprey.packages.appPath` and `osprey.packages.localRegistry.serverPath`. The package hashing test, the local registry stager and `registry-serve` moved to osprey-packages. `daw-clicks.swift` and `sample-attribution.py` moved to Perception.

**Moved, verified** against pre-split `main` (edea7658c): osprey-packages holds all 377 files its `paths` own, and Perception all 186 (now 188 with the two tools). None is still tracked here. The only content changes are the split's own edits: the registry contract test, Perception's Pages path prefix and each repo's new make file.

### Light Orchestra becomes Perception Studio's controller [REPO-SPLIT-ORCHESTRA]

`@osprey/synth` moved to Perception (`src/synth`), so Light Orchestra moved there too: its kernel, session, controller, macOS host and journeys are Perception's `src/orchestra`, and ospreylang holds none of it. Light Orchestra stops being a separate app. Its phone controller becomes a controller for Perception Studio, and Studio takes over its capabilities: QR invites, authenticated WebSocket sessions, multitouch ribbons, per-controller instruments and effects, and silencing every note.

## Canary tests ospreylang keeps [REPO-SPLIT-CANARY]

App smoke canaries of Osprey Native (`casting`), Perception (`perception`) and osprey-packages (`packages`) run on Linux (`test-canary`), macOS (`test-apple` Canaries) and Windows (`ci-windows` Canaries) via `make _canaries`. 🔌 **Remaining under [#561](https://github.com/Nimblesite/osprey/issues/561):** VSIX workbench bundling stays suspended until `@osprey/workbench` ships for the new error model.

**Circuit breaker [REPO-SPLIT-CANARY-BREAKER]:** a canary named in `scripts/ci/canary-breaker.txt` is skipped by `make _canaries` and `make split-canaries`, which print `BREAKER <name>: tripped, skipped (<issue>: <reason>)` in its place; every other canary runs. A canary is tripped only while its repository's `main` is red for a reason this repository cannot fix, and every line names the osprey issue that tracks the fix. The line is deleted the moment that `main` is green again. `scripts/ci/ci-scope.test.mjs` holds every canary to the breaker and every tripped line to its issue.

**Flutter and AI [REPO-SPLIT-CANARY-FLUTTER-AI]:** [flosprey](https://github.com/Nimblesite/flosprey) and [osprey-ai](https://github.com/Nimblesite/osprey-ai) build with the released compiler. `test-split-canaries` (Linux, code changes only) runs `make split-canaries` (`scripts/ci/split-canaries.sh`) against the `build` artifact, one runner per repository. It checks out each repository's `main`, lays its registry packages with that repository's own setup, and runs its suites under GC and ARC through its own `scripts/test.py` (plus `osprey-ai`'s weightless `scripts/gpt2.py`): every osprey-ai package, application port, Qwen and GPT-2 suite, and every flosprey golden suite with the Bookstore sample. The real `ollama` and `openai` clients then drive osprey-ai's Qwen server, and every project of both is checked with `--warnings-as-errors`, except those flosprey's own `scripts/known-failures.txt` lists.

**Native's suites [REPO-SPLIT-CANARY-NATIVE]:** the same job lays Osprey Native's `main` over the checkout, with the folders its apps read from osprey-ai and osprey-examples (its `scripts/split-repos`), and `scripts/ci/native-suites.sh` runs 27 host-free package and example suites under GC and ARC. A second canary, `osprey-native-checks`, checks every project of Osprey Native with `--warnings-as-errors` and runs the doctests of `@osprey/native` and `@osprey/design`.

**The package manager [REPO-SPLIT-CANARY-PACKAGES]:** the same job checks out [osprey-packages](https://github.com/Nimblesite/osprey-packages)' `main` and `scripts/ci/packages-canary.sh` builds its client under GC and its registry server under ARC with warnings as errors, runs that repository's own `make canary` (fixtures and schema, the whole package frontend and the consumer flow against the sample registry), checks 6 hosted/site/blocker modules with `--warnings-as-errors`, runs its 4 publication scripts, and runs every suite under both GC and ARC (zero live objects in each ARC run). Each test, script and module check is one check. The two smoke journeys in `make _canaries` stay, because they also run on macOS and Windows.

**MutantKit [REPO-SPLIT-CANARY-MUTANTKIT]:** the same job checks out [mutantkit](https://github.com/Nimblesite/mutantkit)'s `main`, checks 13 engine, generator and model packages/CLIs with `--warnings-as-errors`, and runs its `model`, `engine`, `generator-osprey`, `generator-python`, `generator-c` and `generator-antt` test suites under GC and ARC (zero live objects).

**No empty canary [REPO-SPLIT-CANARY-FLOOR]:** each of these canaries must end with `<n> checks, 0 failed` for at least its floor of checks (182 for osprey-ai, 53 for flosprey, 179 for osprey-examples, 1416 for osprey-packages, 54 for osprey-native, 414 for osprey-native-checks, 189 for perception, 175 for mutantkit). A floor is the count last seen and only goes up. A selection that matches nothing, a run with no summary or a suite that shrank is red. So is one failed step, or one ARC run that reports no live-object count. `app-smoke.sh` requires exactly one passing test per journey for the same reason.

**Examples [EXAMPLES-CANARY]:** [osprey-examples](https://github.com/Nimblesite/osprey-examples) builds with the released compiler too. The same `make split-canaries` runs its `scripts/test.sh` with this compiler: every example builds with warnings as errors under GC and ARC, every golden and suite passes, and the AST map files every node of this checkout's `ast.td`, so a compiler or AST change that breaks an example fails here before it merges. The compiler, formatter and language server tests that use its programs as fixtures (Talon Bank's server, the graphics scenes, the four-flavor project, the profiling programs, the tensor backends) read the clone `make _checkout_examples` puts in `target/downstream/osprey-examples`, as do the Apple and Windows host targets, which pass `OSPREY_REPO` for this repository's build scripts. Its paths match this repository's, so Osprey Native lays its Talon app and CMS editor beside them.

**In-repo canaries [EXAMPLES-CANARY-IN-REPO]:** two examples live in this repository so a break never waits on a clone. The `handlers` examples (`src/osprey/examples/handlers`) print their goldens byte for byte from both flavors under GC and ARC in the `effects_suite` Rust tests, and `staging-scope.osp` runs in `staged_suite`. The Clean Architecture todo app (`src/osprey/examples/cleanarch_todo`, a port of jasontaylordev/CleanArchitecture under MIT, see its `NOTICE.md`) builds with warnings as errors and its whole suite of at least 104 tests passes under GC and ARC on this checkout's `@osprey/json` (`make example-canaries`, in CI's `test-canary`). The other comparison programs in `handlers` (Koka, OCaml, Eff, Effekt) run only through its `run.sh`.

Each split repo has **one** `make canary` target holding its major end-to-end tests. Ospreylang calls it (`make _canaries`) and never copies its recipe.

| Repo | `make canary` |
|---|---|
| osprey-packages | The fixture and schema suite, the package frontend suite and the `e2e` consumer flow against `sample-registry` |
| perception | The Prism synth's host-free journeys, the song renderer under ARC and, on macOS, the daw replaying `smoke.jsonl` in the GPUI host |

ospreylang CI runs, on every build, from each split repo's `main`:

- `test-canary` (Linux): both canaries, the package-consumers contract, and every project built on `@osprey/json`, the laid studio included.
- `test-apple`'s Perception part: both canaries on macOS, so the GPUI smoke runs.
- `ci-windows`: both canaries on Windows (`make _canaries` under MSYS2).
- `winui`: Prism's `synth.dll` built and self-tested on Windows with the other apps.
- `test-rust`: the compiler-side tests that use the split code, unchanged: the editor's wasm boundary build, the daw song renders, and the ambient builtin inventory against the registry's `surface.osp`.
- `build` and `test-extension`: the package client, registry server, package workspace and registry design, staged only for the extension's package tests (`_vsix_bundle_packages`, `_vsix_package_design`, `VSIX_PACKAGES=1`).

These were **removed from ospreylang CI** and run only in their own repo: `build-registry-hosted`, `test-registry-gc`, `test-registry-arc` and `test-registry-hosted` (now osprey-packages' `build`, `test` and `test-hosted`), the GPUI DAW part, and the daw, Prism and VST targets in the platform Makefiles.

## Cross-repo breaks [REPO-SPLIT-BREAKS]

- **An ospreylang PR turns a canary red:** fix it on the split repo's `main` first, then rerun the ospreylang PR. Merging red is never allowed.
- **A split repo needs a compiler fix:** fix it in ospreylang, release it, then bump `osprey-version` in the split repo.
- `osprey-version` is bumped by hand on each ospreylang release. There is no scheduled bump workflow, which saves spend.

## Native host and package distribution

Settled 2026-12-04 by osprey, osprey-native, Perception and osprey-packages (all acknowledged).


- **Host binaries** ship only as Nimblesite/osprey-native GitHub Release kits: `kits.json` sha256 per archive, cosign-signed `SHA256SUMS` and build provenance. The `osprey-native` launcher ships through Homebrew and Scoop. No registry or repository ever carries a host binary [REPO-NO-ARTIFACTS].
- **The registry** (packages-api.ospreylang.dev) carries Osprey source packages only [PACKAGE-SCOPE]. Each package binds its own source repository: `@osprey/native` binds osprey-native; `@osprey/graphics`, `json`, `signal_flow` and `uitest` bind this repository at their subdirectory.
- **Compatibility:** a kit is built for one compiler's frame layout. Each kit's manifest records that compiler version and the launcher refuses a mismatch by name; Native v0.2.0 adds the version to `kits.json` so the refusal happens before download.
- **Consumers** (Perception, packages) use the released compiler and launcher, each pinned by version and SHA-256 checked before unpacking. They never use source overlays or source builds.
- **Packages ship only through the registry [REPO-SPLIT-DISTRIBUTION].** No Osprey package (`.osp`/`.ospml` source) ships inside the compiler tarball, the VSIX, a host kit, a GitHub Release asset, Homebrew or Scoop. Those channels carry only artifacts holding non-Osprey binaries: the compiler, the launcher and host kits. The release already enforces this for the VSIX; the compiler tarball carries no packages from v0.36.0 on. v0.34.0's tarballs bundled `osprey-pkg` and `registry/@osprey/*`: that channel is banned and those assets are superseded, so pin v0.37.0 or later. osprey-native deletes its `packages` kit in its next release ([NATIVE-DISTRIBUTION], osprey-native 41b1d435).

## Publishing this repository's packages [PACKAGE-HOSTED-PUBLISH-CI]

1. **User (package admin, passkey):** create each `@osprey/<name>` and bind it to Nimblesite/osprey, branch `main`, subdirectory `src/osprey/packages/<name>` (`POST P/repository-bindings`).
2. **User:** sign a workflow grant per package naming `.github/workflows/publish-packages.yml` and `refs/heads/main` [PACKAGE-HOSTED-PUBLISH-CI-GRANT].
3. **Ospreylang:** `publish-packages.yml` runs on push to main (never on pull requests), with `id-token: write`. It runs one `Nimblesite/osprey-packages/.github/actions/release` step per package, with `project: src/osprey/packages/<name>` and `osprey-pkg-version: v0.2.1` or later.
4. **Registry:** the scanner publishes each `@osprey` release. No approval is needed.
