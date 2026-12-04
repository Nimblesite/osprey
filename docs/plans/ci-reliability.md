# CI reliability and coordinated pushes

Goal: one exact, fully verified commit reaches each branch push, no parallel agent cancels an in-flight run, and the platform test suites give deterministic results without retries, wider timeouts or timing races.

## 🛑 Zero warnings: CI fails on ANY warning [CI-ZERO-WARNINGS]

- [ ] **CI MUST fail if the repository has even one warning.** Every lint the CLI or the language server reports at `warn` or above fails the required `CI` check. That covers `redundant-annotation`, `repeated-literal`, `unused-*`, `unused-import`, `closing-run` and the rest, plus compiler warnings. It applies to every tracked program: `src/osprey/tests/`, `src/osprey/examples/`, `src/osprey/packages/`, benchmarks and website snippets. The only exceptions are `failscompilation/` and the deliberate `test-skipped` cases. Today `scripts/ci/check-programs.py` only appends warnings to its log, so this one, shown in the editor, stays green in CI: `src/osprey/tests/core/collections/nested_generic_collections.test.osp:19:52 redundant-annotation: redundant type annotation on parameter `present` of `chooseByCollection`: inference derives `U` without it`. Done means:
  - `make _check_programs` passes `--warnings-as-errors`, or fails on any `warning:` line;
  - its test (`scripts/ci/test-check-programs.mjs`) proves that a planted warning turns the job red;
  - the CLI and the editor report the same warnings, so an editor-only warning is a bug;
  - every existing warning is fixed in the same change, never suppressed by `[lints]` or `allow`.

## ⚡ Analyzer performance [ANALYZER-PERF] (#467, #384)

`--check --warnings-as-errors` is the critical path of multi-project CI (Perception's 15 projects / ~27k statements take 14 min 28 s on 4 cores; `studio/test`'s 4,521 statements take 173 s for `--check --no-warnings` and 370–531 s with `--warnings-as-errors`, #467). `--check --warnings-as-errors` must cost a small constant over `--check`, and `--check` itself must scale near-linearly with statement count; `osprey lsp` must keep bounded RSS and idle at 0% CPU (#384).

- [x] **[ANALYZER-PERF-BASELINE]** Reuse the already-computed `CheckedProgram` snapshot in `osprey-cli/src/warnings.rs::analysed` and `osprey-types/src/redundant.rs` (`Proofs`): stop recomputing the whole-program baseline solve when `gate()` / `check_and_publish()` just solved it. (done: `CheckedProgram` retains `source_types`, reuses it in `unused_symbols`, `redundant_annotation_sites` and `redundant_callbacks`; `pipeline.rs::report_type_errors` passes `CheckedProgram` to `report_warnings`)
- [ ] **[ANALYZER-PERF-SCC]** Scope redundant-annotation trials (`redundant.rs`, `redundant_blame.rs`, `redundant_slice.rs`) to the minimal strongly-connected binding group (SCC) and its direct callers/dependents instead of cloning and re-inferring the entire program per proof.
- [ ] **[ANALYZER-PERF-ROOTS]** Skip redundant-annotation proofs for sites outside the target project's own source roots (or gate cross-root checks behind an explicit flag) so shared roots like `src/synth/src` are not re-proved 15 times across dependent projects (#467).
- [ ] **[ANALYZER-PERF-CACHE]** Cache per-file / per-SCC analysis and redundant-annotation proofs keyed by `(source content hash, dependency signature, compiler version)` on disk (`target/osprey-cache` or project cache) and in `osprey-lsp/src/project_cache.rs`, so shared source roots and unchanged modules are proved once across CLI invocations and editor edits.
- [ ] **[ANALYZER-PERF-INFER]** Profile and eliminate super-linear hotspots in `osprey-types` base inference (`Checker::infer_expr`, `resolve_field_uses`, `positional_arg_types`, `infer_record_field_type`, `generalize_with_obligations`, environment/substitution cloning) driving the 173 s `--check --no-warnings` baseline on 4,521 statements.
- [ ] **[ANALYZER-PERF-LSP]** Bound `osprey lsp` memory and CPU (#384): exclude `target/`, `build/`, `node_modules/` from workspace discovery/watchers, cancel superseded analysis runs on edit, and bound `project_cache` retention so RSS stays flat and idle CPU stays near 0%.
- [ ] **[ANALYZER-PERF-GATE]** Add deterministic cost-count and scaling regression tests (`osprey-types/src/redundant_cost_tests.rs` + a synthetic multi-thousand-statement multi-project fixture) pinning: zero duplicate baseline solves, bounded trial/AST-node work per suspect, shared-root cache reuse across projects, and a small constant ratio between `--check --warnings-as-errors` and `--check --no-warnings`.

## Push protocol

- **[CI-PUSH-LOCK]** Only the agent holding the TMC lock `PUSH-<branch>` pushes; every other agent commits locally and messages the holder which commits to include.
- **[CI-PUSH-GREEN]** A push follows a `make ci` pass on the exact commit being pushed: `target/ci-green` equals `git rev-parse HEAD`. CI checks for a clean checkout at both ends of the run, verifies that HEAD still names the starting commit before writing approval, and finishes source validation and the dependency audit before lint and test even with parallel Make.
- **[CI-PUSH-ONE-RUN]** No push while a CI run on the branch is queued or in progress; the only exception is the fix for that run's red, pushed after it finishes.
- **[CI-PUSH-RED-OWNER]** The lock holder owns the run to green: on red, fix locally, run `make ci` again and push once with `git push origin "$tested:refs/heads/$branch"`.
- `cancel-in-progress: false` stays in `ci.yml` and in every workflow it calls (`ci-windows.yml`, `gpui.yml`, `winui.yml`).

To locate duplication in a change, run `git diff --no-ext-diff origin/main -- | target/ci-tools/deslop . --diff - --only-changed --nohtml --nojson --output target/deslop-pr`; `make _deslop` (inside `make lint`, hence `make ci`) remains the whole-repository gate within the `.deslop.toml` ceiling. `node scripts/ci/preflight.mjs --list --only='gpui\.yml:|winui\.yml:'` lists the desktop replay commands, each run on its native host. A diagnostic build must surface the first source-proof specialization error [TYPE-EFFECT-PROOF-COUNT].

## Flake-fix contract

Root-cause fixes only: no retries, no wider timeouts hiding a race, no skipped tests; replace sleep-then-assert with an observable signal. Tick an item only after its suite passes twice in a row under `make -j9`, beside its AddressSanitizer twin. Loopback tests take one process-wide, bindable port block selected before `main`, propagated with `OSP_TEST_PORT_BASE` and read through `test_port(offset)` [CI-TEST-PORTS]; no fixed cross-suite ports or per-translation-unit port bases.

## Runtime and Rust test timing

- [ ] Replace the remaining wall-clock ceilings in `src/toolchain/compiler/runtime/http_read_tests.c` (`expect_prompt`, the malformed-head cases, the status-only builtins, the `expect_linear_scan` bound) and `http_tls_tests.c` (the 3 s two-handshake bound) with assertions on the deadline mechanism, keeping the lower-bound timeout checks without failing because a loaded runner delayed observation.
- [x] `package_matrix.rs` (`src/toolchain/crates/osprey-cli/tests/common/`) still requires genuine worker overlap within 2 s: keep the ordering assertions deterministic and make the overlap observation robust to an oversubscribed runner without silently weakening the scheduler contract. (done: workers rendezvous on a condvar and release in reverse order, so overlap and ordering hold with no wall-clock window)
- [x] `bounded.rs` in the same folder polls process-group RSS by spawning `ps` every 50 ms: reduce watcher overhead and keep every caller's deadline configurable for cold or loaded CI runners. (done: `ps` samples every 200 ms while exit polls every 10 ms, and `OSPREY_TEST_DEADLINE_SCALE` >= 1 scales every deadline)
- [x] `agent_check_budget.rs` gates lowering growth on a wall-clock ratio: count IR growth instead. (moved: the file left with the Osprey Agent to Nimblesite/osprey-native in #454 [REPO-SPLIT-NATIVE-APPS]; that repository owns the fix)
- [x] VS Code `profiler-cpu-sessions.test.ts` and `profiler-cpu-e2e.test.ts` sleep before asserting samples arrived and `debug-panel.test.ts` sleeps 30 ms before asserting an async update: wait for the samples and UI state. (done: each sleep polls the listed session or the panel state it asserts)
- [ ] Multi-shot review leftovers [MULTI-HANDLE-MANY]: compile time grows about cubically with many resumes in one arm and overflows the Rust stack near 10,000; resume is capped near 512 by the syntax nesting limit; the native stack overflows at a depth of 8,000; the false rejections of a closure built from resume results and of a handler value passed as a parameter returned when `113404804` was reverted (`7a4d8b04e`). Check: a named regression in `src/osprey/tests/regressions/effects/` for each.

## Job deadlines and capacity

- [ ] Size job timeouts from measured p95 durations: `Tests: C runtime (coverage)` (`test-c-runtime`) still has a 14-minute limit over concurrent coverage and ASan suites, and seven jobs had overruns on reruns that later went green; split sanitizer work without running suites twice.
- [ ] Shorten the next critical paths, the `Tests: Rust workspace (rest)` shard (17 min) and the WinUI job (16 min), and the macOS runner wait (iOS Inbox started 13 min late); keep the 16-worker pool, whose 15m13s median beat the batched baseline against the 17-minute target. (rest: fiber_lifetime's 96 s moved to the packages shard, which had 4 min of slack; WinUI and macOS waits remain)
- [ ] **[CI-CACHE-MAIN]** A new PR restores only its own caches or main's, and CI runs only on pull requests, so main had none and every new PR built cold (PR #452's `GPUI host (ubuntu-latest)` was cancelled at 20 minutes, still compiling). [`cache-main.yml`](../../.github/workflows/cache-main.yml) builds the slow Linux caches under main once per merge. Tick it when a new PR's first run restores them.
- [ ] (verify) The hosted gates last observed green at `4f3215fa8` stay green on the current push: the FerroUI dependency audit, the desktop replays within the 20-minute limit, the Linux DAW suite and the WinUI Prism replay.

- [x] Documentation example jobs overran their limits (wasm 6 min, native 8 min) after the corpus grew to 2,889 examples: `osprey --doctests` splits documented declarations by `OSPREY_DOCTEST_SHARD=part/parts` and CI runs five shards per target (`d7dab681d`, `d59f8b1c5`).
- [x] The emitted-IR proof gates ran serially past the proof job's 25 minutes: each gate replays its theorems as bounded parallel jobs (`scripts/proof/replay.sh` `spawn`/`await_all`), CI runs them in three parts weighed by theorem count, and the coverage cross-check runs in its own job on their uploaded translations (`6418da95a`, `53ca06ec3`).
- [x] Duplicate test binaries merged: 17 osprey-project, 11 osprey-syntax and 14 osprey-cli integration binaries into shared suites, so each links once (`bd7993c5d`, `9705102e0`, `2358fa37d`).
- [x] Blind sleeps in C HTTP/TLS, Rust runner and VS Code WASI tests became atomic gates or short-interval polls (`f75b2bbad`, `9831eba5b`, `9c144a2d3`, `b5e540938`).

## App and UI harness timing

- [x] Talon Bank iOS journey: `hold ()` in `src/osprey/examples/talon/backend/main.ospml` stops serving on any `readFile` error; distinguish an absent marker from transient read failures (`ledger.js` prints server output when it exits while serving).
- [x] VS Code workbench-browser profiler tests: the 3000 ms default locator timeout and the Library button's 5 s idle wait in `test/suite/profiler-kit.ts` have failed on attempts that later went green; wait on the actual workbench state with a CI-appropriate bound. (done: the waits already watch `aria-busy`, enablement and frames; every one now shares `UI_MS`, 15 s times `OSPREY_TEST_DEADLINE_SCALE`, under a suite timeout of four of them)
- [x] The dead-worker call must settle before the event loop turns once; the DAP harness's 30 s session/stop deadlines in `dap-harness.ts` CI-configurable while retaining hang detection (done: `OSPREY_TEST_DEADLINE_SCALE` >= 1 multiplies every DAP and mocha deadline, refused when malformed).
- [ ] WinUI: `Undrawn` in `src/toolchain/hosts/winui/OspreyHost/SelfTest.cs` still takes an undrawn layout as drawn after 3 s (fail-open); `goldens.ps1` compares raw pixels sensitive to font, GPU, DPI and compositor changes (pin rendering inputs or assert structurally on text-bearing regions); `self-test.ps1` names the unfinished step when the journey budget expires.
- [ ] WinUI `CapabilitiesTests.cs` must observe request start before cancelling instead of `Task.Delay(300)`; Osprey Native's `src/osprey/examples/agent/self-test.ps1` must use a per-run workspace instead of deleting the shared `osprey-agent-work` directory.
- [ ] `scripts/mobile/window-picture.ps1` must poll for a real window rather than sleep once for 20 s; Osprey Native's storage app's C-drive self-test (`src/osprey/examples/storage/self-test-drive.json`) must expose walk progress or completion instead of its 60 s and 45 s sleeps.
- [ ] `src/toolchain/hosts/synth_vst/build.py`: replace the PID-reuse teardown probe and the 5 s VST graph response deadlines with child-handle or exit-sentinel synchronization sized for payload and CI load; keep the queue-empty poll event-driven.
- [ ] Bank browser goldens: pin Chromium and fonts to the recording image, or keep screenshots as artifacts while accessible journey state supplies the assertions (the 0.5% full-page pixel budget is renderer-sensitive).
- [ ] Website tests: scale the 20–30 s compiler, wasm/SQLite and playground startup bounds for loaded CI and report timeout separately from assertion failure; replace absolute decoded-frame thresholds and short playback polls with readiness and time-progress assertions; separate the site build from Playwright's 120 s `webServer` budget in `src/toolchain/website/playwright.config.js`.
- [ ] Port `src/toolchain/hosts/synth_vst/build.py` to Python-flavour Osprey: `_prism_ui_test` and `_prism_vst_ui_test` (`scripts/make/apps.mk`) run it with `python3`, which AGENTS.md bans.

## macOS screenshot goldens

macOS and Windows cannot share goldens, because their native text renderers differ beyond the comparers' tolerance (24 per channel in at most 0.5% of pixels on macOS and 0.2% on Windows); hosted and local Retina runs need separate sets (`agent/goldens/macos-26-ci` and `macos-26`). Every GPUI-based app (the probe, Flock, Painting, signal-flow, Casting, Prism's `_prism_ui_test` and the daw's `daw-gpui` fallback) is being retargeted to the FerroUI host (`src/osprey/packages/ferroui/`): no new GPUI work is planned, the compare lands in the FerroUI self-test, and `src/toolchain/hosts/gpui` is deleted once nothing uses it.

- [ ] Retarget probe, flock, painting, signal-flow and casting to the FerroUI host: `make -C src/toolchain/targets/macos <app>` opens each on FerroUI and its self-test runs there [NATIVE-FERROUI-RETARGET].
- [ ] Retarget Prism and the daw's `daw-gpui` fallback to the FerroUI host: `make -C src/toolchain/targets/macos synth` and `daw` open on FerroUI and `_prism_ui_test` runs without `GPUI_HOST_BIN` [NATIVE-FERROUI-RETARGET].
- [ ] The FerroUI self-test compares against committed goldens in a compare and an update mode, reusing the tolerance rule of the Swift host's `src/toolchain/hosts/swift/Sources/OspreyShared/Nodes/SelfTest.swift`; the GPUI self-test writes PNGs under `target/gpui-self-test/` without comparing them.
- [ ] `<app>`, `<app>-headless` and `<app>-update` targets in `src/toolchain/targets/macos/tests/Makefile` write `<app>/goldens/macos-26-ci/`.
- [ ] `tally` and `storage` take pictures on macOS (today a view check and a smoke run) and commit `goldens/macos-26-ci/`.
- [ ] The desktop app workflow (`gpui.yml`, renamed when the GPUI host goes) runs the compare on `macos-latest` as part of the required `CI` check.
