# CI reliability and coordinated pushes

**Open issues:** [#1053](https://github.com/Nimblesite/osprey/issues/1053) banned eagle emoji · [#348](https://github.com/Nimblesite/osprey/issues/348) CI reliability and cost · [#349](https://github.com/Nimblesite/osprey/issues/349) duplication measurement gaps · [#573](https://github.com/Nimblesite/osprey/issues/573) coverage campaign: 95% per-crate floors · [#386](https://github.com/Nimblesite/osprey/issues/386) disk use over 60 GB · [#697](https://github.com/Nimblesite/osprey/issues/697) flaky LSP cross-file hover test · [#813](https://github.com/Nimblesite/osprey/issues/813) projects below 95% test coverage ([CPP.2](../proofs/contracts-and-verified-code.md#coverage-per-project-coverage-per-project)) · [#867](https://github.com/Nimblesite/osprey/issues/867) `osprey test` passes a suite that exits 0 partway · [#883](https://github.com/Nimblesite/osprey/issues/883) a `Fail` returned by a module's test case is reported ok · [#1012](https://github.com/Nimblesite/osprey/issues/1012) `osprey test --filter` passes when nothing matches · [#717](https://github.com/Nimblesite/osprey/issues/717) Dart `--coverage-json` counts comments and prelude lines · [#1032](https://github.com/Nimblesite/osprey/issues/1032) a test whose body ends in an error passes · [#978](https://github.com/Nimblesite/osprey/issues/978) Deezl and the Overwatch extension have no coverage gate · [#979](https://github.com/Nimblesite/osprey/issues/979) CI does not lint Osprey code in the docs · [#980](https://github.com/Nimblesite/osprey/issues/980) release tooling missed the ML grammar and the Overwatch extension · [#772](https://github.com/Nimblesite/osprey/issues/772) per-test line coverage · [#622](https://github.com/Nimblesite/osprey/issues/622) over half the repository is copied or generated · [#981](https://github.com/Nimblesite/osprey/issues/981) port the benchmark report scripts to Osprey · [#1033](https://github.com/Nimblesite/osprey/issues/1033) `[lints]` cannot be set once for a repository

Goal: one exact, fully verified commit reaches each branch push, no parallel agent cancels an in-flight run, and the platform test suites give deterministic results without retries, wider timeouts or timing races.

📍 **Paths that start `osprey-native/` or `perception/` are in [Nimblesite/osprey-native](https://github.com/Nimblesite/osprey-native) or [Nimblesite/perception](https://github.com/Nimblesite/perception), not here ([REPO-SPLIT-NATIVE-APPS]).** Those items are fixed and tested in that repository; this plan tracks them until its own plan does.

## 🛑 Zero warnings: CI fails on ANY warning [CI-ZERO-WARNINGS]

- **CI MUST fail if the repository has even one warning.** Every lint the CLI or the language server reports at `warn` or above fails the required `CI` check. That covers `redundant-annotation`, `repeated-literal`, `unused-*`, `unused-import`, `closing-run` and the rest, plus compiler warnings. It applies to every tracked program: `src/osprey/tests/`, `src/osprey/examples/`, `src/osprey/packages/`, benchmarks and website snippets. The only exceptions are `failscompilation/` and the deliberate `test-skipped` cases. Today `scripts/ci/check-programs.py` only appends warnings to its log, so this one, shown in the editor, stays green in CI: `src/osprey/tests/core/collections/nested_generic_collections.test.osp:19:52 redundant-annotation: redundant type annotation on parameter `present` of `chooseByCollection`: inference derives `U` without it`. Done means: (done: `scripts/ci/check-programs.py` lowers with `--warnings-as-errors`, `scripts/ci/test-check-programs.mjs` proves planted warnings turn the gate red, and `nested_generic_collections.test.osp` + tracked corpus pass cleanly)
  - `make _check_programs` passes `--warnings-as-errors`, or fails on any `warning:` line;
  - its test (`scripts/ci/test-check-programs.mjs`) proves that a planted warning turns the job red;
  - the CLI and the editor report the same warnings, so an editor-only warning is a bug;
  - every existing warning is fixed in the same change, never suppressed by `[lints]` or `allow`.

## Push protocol

- **[CI-PUSH-LOCK]** During a FREEZE (a PR race or a release) only the holder of the TMC lock `captain:osprey` pushes, in a factory loop only the holder of `factory:<F>`; every other agent commits locally and sends the holder its commits. Otherwise each agent merges the branch's newest commits and pushes its own.
- **[CI-PUSH-GREEN]** A push follows a `make ci` pass on the exact commit being pushed: `target/ci-green` equals `git rev-parse HEAD`. CI checks for a clean checkout at both ends of the run, verifies that HEAD still names the starting commit before writing approval, and finishes source validation and the dependency audit before lint and test even with parallel Make.
- **[CI-PUSH-ONE-RUN]** No push while a CI run on the branch is queued or in progress; the only exception is the fix for that run's red, pushed after it finishes.
- **[CI-PUSH-RED-OWNER]** The lock holder, or without one whoever pushed, owns the run to green: on red, fix locally, run `make ci` again and push once with `git push origin "$tested:refs/heads/$branch"`.
- **[CI-COMMIT-OWN-PATHS]** Commit with `git commit -- <own paths>` after checking `git diff --cached --stat`; never `add -A`, `add .` or `commit -a`, which sweep up other agents' unchecked work.
- **[CI-SWEEP-GATES]** A lint sweep or rule change runs every gate it can affect before committing (`make _conformance-ownership`, the package's `--doctests`, `make _check_programs`, the rule's Rust tests), updates those tests in the same commit and names the passing command in the message. Goldens print values that are identical on every platform.
- `cancel-in-progress: false` stays in `ci.yml` and in every workflow it calls (`ci-windows.yml`, `gpui.yml`, `winui.yml`).

To locate duplication in a change, run `git diff --no-ext-diff origin/main -- | target/ci-tools/deslop . --diff - --only-changed --nohtml --nojson --output target/deslop-pr`; `make _deslop` (inside `make lint`, hence `make ci`) remains the whole-repository gate within the `.deslop.toml` ceiling. `node scripts/ci/preflight.mjs --list --only='gpui\.yml:|winui\.yml:'` lists the desktop replay commands, each run on its native host. A diagnostic build must surface the first source-proof specialization error [TYPE-EFFECT-PROOF-COUNT].

## Gates and hygiene: done, awaiting verify-release

- [x] [#349](https://github.com/Nimblesite/osprey/issues/349) Merge the two identical channel-alias tests into one over eight pairings (`efefcb317`); the pinned Deslop reads the C runtime and parses 326 of 327 ML files.
- [ ] [#349](https://github.com/Nimblesite/osprey/issues/349) `src/osprey/tests/core/arithmetic/deep_integer_expressions.test.ospml` hits Deslop's 500-level depth limit, so Deslop does not measure it: raise the limit in Deslop, ❌ an exclusion here.
- [x] Merge `main` at v0.41.1 into the branch and keep the release workflow equal to main's plus the SHA pins (`94cdfe1bb`); the preflight contract counts the thirteenth proof gate (`1fa96cbf5`).
- [x] [EDITOR-VSIX-BUNDLE-REPLACE] `make _vsix_bundle` replaces the bundled compiler by rename: overwriting it in place while an editor ran it got `cmp` in `_vsix_verify` killed on macOS (found in release prep; fix and `scripts/ci/vsix-bundle-replace.test.mjs` in `a411afc08`).
- [x] [CONCURRENCY-CHANNEL-LIFETIME] `channel_create` makes the channel before its handle. The refusal test in `fiber_runtime_tests` failed 5 of 5 on the coverage build whenever no stale word kept the handles' page mapped: the refused creation had already mapped a collector page for its handle, and the test counted that page against it (found in release prep; a reclaimable page, not a leak). The test now refuses the record and the buffer in turn and requires that the refusal asked the collector for no object, which fails against the old order in every build (`29f58b8ce`, `e7cc8b27f`; twice in a row under `make -j9` beside its AddressSanitizer twin).
- [x] `memory_gc.c` is back over its 93% coverage floor on macOS: #562 added `osp_alloc_string` with no test in the collector's own suite, which left the best suite at 92.68%. The string table now runs every length and refused size through both string entries and the snapshot hooks are checked: 95.61% (`398c158bd`, `e7cc8b27f`; found in release prep).

- [x] [CONCURRENCY-FIBER-LIFETIME] `finished_fibers_are_reclaimed_in_every_backend` ran past its 120 s deadline on a busy machine: each native fiber is a thread, and starting one across CPUs waits for the scheduler (0.5 ms each at load 7, with 5% CPU used). The program runs on one CPU now, 20 µs a fiber at the same load, and a quarter of the native fibers under a quarter of the peak finds the same leak per fiber.
- [x] [PROF-TESTING] The extension test "a measured hot line navigates to the actual runtime source" profiled a demo that used 2 ms of CPU: 22 of 100 captures on a busy machine named no line of it. The demo now uses 170 ms: 0 of 100.

## Flake-fix contract

Root-cause fixes only: no retries, no wider timeouts hiding a race, no skipped tests; replace sleep-then-assert with an observable signal. Tick an item only after its suite passes twice in a row under `make -j9`, beside its AddressSanitizer twin. Loopback tests take one process-wide, bindable port block selected before `main`, propagated with `OSP_TEST_PORT_BASE` and read through `test_port(offset)` [CI-TEST-PORTS]; no fixed cross-suite ports or per-translation-unit port bases.

## Job deadlines and capacity

- [ ] [#1053](https://github.com/Nimblesite/osprey/issues/1053) [REPO-NO-EAGLE] is red on its three planted emojis and green on the tree, in CI.
- [ ] A whole CI run takes 39 to 43 minutes; the rule is 20 ([CI-PHASES]).
- [ ] `make _repo-rules` runs on a Mac. It needs GNU `xargs` and `grep`, so only CI shows its reds.
- [ ] A pull request that changes `deploy-pages.yml` builds the website with a released compiler. v0.52.1's deploy failed on that, and no pull request could show it.
- [ ] **Pull requests that wait for the owner.** ❌ Merge them without the owner's word: the manual start of the release workflow in [osprey-packages 274](https://github.com/Nimblesite/osprey-packages/pull/274), [osprey-native 156](https://github.com/Nimblesite/osprey-native/pull/156), [Deslop 730](https://github.com/Nimblesite/Deslop/pull/730) and Agent PMO 37.
- [ ] Shorten the next critical paths, the `Tests: Rust workspace (rest)` shard (17 min) and the WinUI job (16 min), and the macOS runner wait (iOS Inbox started 13 min late); keep the 16-worker pool, whose 15m13s median beat the batched baseline against the 17-minute target. (rest: fiber_lifetime's 96 s moved to the packages shard, which had 4 min of slack; its five longest test files are a shard of their own; WinUI and macOS waits remain)
- [ ] **[CI-CACHE-MAIN]** A new PR restores only its own caches or main's, and CI runs only on pull requests, so main had none and every new PR built cold (PR #452's `GPUI host (ubuntu-latest)` was cancelled at 20 minutes, still compiling). [`cache-main.yml`](../../../.github/workflows/cache-main.yml) builds the slow Linux caches under main once per merge. Tick it when a new PR's first run restores them.
- [ ] (verify) The hosted gates last observed green at `4f3215fa8` stay green on the current push: the FerroUI dependency audit, the desktop replays within the 20-minute limit, the Linux DAW suite and the WinUI Prism replay.


## Change sensitivity [CI-SCOPE]

The rule: a job runs only when the change can affect what it tests. Audited job by job on 2026-12-18, and each fix carries a contract test in `scripts/ci/ci-scope.test.mjs`:

- [x] A PR that changes only the Lean proof sources (`src/toolchain/benchmarks/proof`) ran no proof gate, because `build` skipped on `benchmarks`. `build` now runs on it too.
- [x] `test-website` ran on every PR. The classifier's `site` output now fails closed: only plans and agent instructions (`docs/plans`, `.agents`, `.claude`, `AGENTS.md`, `CLAUDE.md`) skip it.
- [x] `cache-main.yml` reseeded every cache after every merge. It now runs only after a merge that changed code, because the scope action diffs a push against its `before` commit.
- [x] Every new PR's nine proof legs built the Lean proof tools from source. `cache-main.yml` now seeds them under the key the legs restore.
- [x] `ci-windows.yml` ran a second classifier job. It now takes ci.yml's `code` as an input.
- [x] The Python app ports, GPT-2 parity, Qwen and vendored-Flutter jobs moved to osprey-ai and flosprey. Here only their canaries run ([REPO-SPLIT-CANARY-FLUTTER-AI]).
- Rejected: per-area buckets (extension-only, FerroUI-only). None of main's last 261 squashed commits touched only one of those areas, so the buckets would save nothing, and the coverage gate would need a redesign to accept skipped producers.
- Kept: the PR-time `make audit`. It catches a new advisory before the release audit refuses the tag.

## App and UI harness timing

- [ ] WinUI: `Undrawn` in `osprey-native/src/toolchain/hosts/winui/OspreyHost/SelfTest.cs` still takes an undrawn layout as drawn after 3 s (fail-open); `goldens.ps1` compares raw pixels sensitive to font, GPU, DPI and compositor changes (pin rendering inputs or assert structurally on text-bearing regions); `self-test.ps1` names the unfinished step when the journey budget expires.
- [ ] WinUI `CapabilitiesTests.cs` must observe request start before cancelling instead of `Task.Delay(300)`; `osprey-native/src/osprey/examples/agent/self-test.ps1` must use a per-run workspace instead of deleting the shared `osprey-agent-work` directory.
- [ ] `perception/src/toolchain/hosts/synth_vst/build.py`: replace the PID-reuse teardown probe and the 5 s VST graph response deadlines with child-handle or exit-sentinel synchronization sized for payload and CI load; keep the queue-empty poll event-driven.
- [ ] Bank browser goldens: pin Chromium and fonts to the recording image, or keep screenshots as artifacts while accessible journey state supplies the assertions (the 0.5% full-page pixel budget is renderer-sensitive).
- [ ] Port `perception/src/toolchain/hosts/synth_vst/build.py` to Python-flavour Osprey: the `synth` and studio test targets in `perception/scripts/make/perception.mk` run it with `python3`, which AGENTS.md bans.

## macOS screenshot goldens

macOS and Windows cannot share goldens, because their native text renderers differ beyond the comparers' tolerance (24 per channel in at most 0.5% of pixels on macOS and 0.2% on Windows); hosted and local Retina runs need separate sets (`agent/goldens/macos-26-ci` and `macos-26`). Every GPUI-based app (the probe, Flock, Painting, signal-flow, Casting, Prism's `_prism_ui_test` and the daw's `daw-gpui` fallback) is being retargeted to the FerroUI host (`src/osprey/packages/ferroui/`): no new GPUI work is planned, the compare lands in the FerroUI self-test, and `osprey-native/src/toolchain/hosts/gpui` is deleted once nothing uses it.

- [ ] osprey-native: retarget probe, flock, painting, signal-flow and casting to the FerroUI host; each opens on FerroUI and its self-test runs there [NATIVE-FERROUI-RETARGET].
- [ ] perception: retarget Prism and the daw's `daw-gpui` fallback to the FerroUI host; `synth` and `daw` open on FerroUI and `_prism_ui_test` runs without `GPUI_HOST_BIN` [NATIVE-FERROUI-RETARGET].
- [ ] The FerroUI self-test compares against committed goldens in a compare and an update mode, reusing the tolerance rule of the Swift host's `osprey-native/src/toolchain/hosts/swift/Sources/OspreyShared/Nodes/SelfTest.swift`; the GPUI self-test writes PNGs under `target/gpui-self-test/` without comparing them.
- [ ] osprey-native: each app's on-screen, headless and update targets write `<app>/goldens/macos-26-ci/`.
- [ ] `tally` and `storage` take pictures on macOS (today a view check and a smoke run) and commit `goldens/macos-26-ci/`.
- [ ] osprey-native: its required `ci.yml` runs the macOS golden compare on `macos-latest`.
