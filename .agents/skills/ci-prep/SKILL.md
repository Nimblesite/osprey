---
name: ci-prep
description: Runs this repo's full CI suite locally, split across agents and timed, alongside the PR's CI, and fixes what fails without ever holding a push. Use before pushing, while a PR's CI runs (/submit-pr), when CI is red, or when the user says "fix ci". Pass --failing to start from the GitHub logs.
---
# CI Prep 🚦

🔄 **[TMC-SYNC](../../../AGENTS.md):** read TMC every 5 minutes in a loop; joining mid-way → read the captain's plan, claim an `open:` job, start now; report each step to the captain, move only on its `GO`.

🛑 **Run it all, block nothing.** Every CI job's `make` target runs locally alongside the PR's CI. ❌ holding a push until it finishes: a found fix goes to the captain at once.

1. 🔴 `--failing` → `gh run view <id> --log-failed` for EVERY failed job; list every failure (test, file, line, error). Fix them all, not just the first
2. 📖 Re-read `.github/workflows/*.yml` and the `ci:` recipe in the [`Makefile`](../../../Makefile) every time. ❌ assume the steps
3. ⚡ **Fastest first, before any test:** `make _deslop` → `make _ci-contracts` → `cargo fmt --check` → clippy, tsc, eslint and Osprey `--warnings-as-errors` of the touched crates and packages → compile. A red here is fixed and sent at once
4. 🏃 Then the tests, shortest suite first, your assigned jobs' targets (`ci.yml` `run:` lines; on a shared dirty tree, every recipe line of `make ci` directly, since its clean-checkout guard only protects the stamp), each under `time`. A target over half its CI `timeout-minutes` is red: split it ([CI-PHASES]). Differential harness: `zsh src/toolchain/crates/run_test_corpus.sh [default|gc|arc]` reports `TEST_CORPUS_FAIL=0`, `TEST_CORPUS_GOLDEN_FAIL=0`, `TEST_CORPUS_GOLDEN_MISSING=0`. Docker down → `open -a Docker`; ❌ skipping it
5. 🔧 A red → run just that test, fix the root cause, rerun it, send the SHA at once; the suite keeps running. ❌ suppressions, skipped tests, dropped assertions, weaker gates, raised timeouts, reruns
6. 🪟 A platform this machine can't run (Windows, Linux-only jobs) → nearest equivalent, and read its CI log first
7. 📋 Post: "<check> PASS|FAIL <SHA> <minutes>"
8. 🤖 Pi: ALWAYS `zai/glm-5.4`. You launched it, you own its output: review every line and fix whatever it breaks
