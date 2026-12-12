---
name: ci-prep
description: Prepares the current branch for CI by running the exact same steps locally and fixing issues. If CI is already failing, fetches the GH Actions logs first to diagnose. Use before pushing, when CI is red, or when the user says "fix ci".
argument-hint: "[--failing] [optional job name to focus on]"
---
<!-- agent-pmo:74cf183 -->

# CI Prep

🎯 Get the branch PR-ready: every CI check green locally, and 🔍 no regressions slipped in on the way.

## Arguments

- `--failing`: a GitHub Actions run is already red. Do **Step 1** first.
- Anything else: a job name to prioritise (still report every failure).

Without `--failing`, start at **Step 2**.

## Step 0 — 🤝 Coordinate on TMC

If other agents work in this repo (check Too Many Cooks `status`):

- 📢 Post your plan, read theirs, and agree who owns which failing job. One job per agent; ❌ two agents on one failure.
- 🔒 `lock` every file before editing it; release it when done.
- 🚦 Only the `PUSH-<branch>` lock holder runs the final `make ci` and pushes. Everyone else commits locally (explicit paths) and sends the holder the SHA.
- 🧠 Strategise together: share failure lists early, split the work so the slowest checks start first, and report each fix with its SHA.

## Step 1 — 📥 Fetch failed CI logs (only with `--failing`)

```bash
BRANCH=$(git branch --show-current)
PR_JSON=$(gh pr list --head "$BRANCH" --state open --json number,title,url --limit 1)
```

Empty array → 🛑 stop: "No open PR found for branch `$BRANCH`. Create a PR first."

```bash
PR_NUMBER=$(echo "$PR_JSON" | jq -r '.[0].number')
gh pr checks "$PR_NUMBER"
RUN_ID=$(gh run list --branch "$BRANCH" --limit 1 --json databaseId --jq '.[0].databaseId')
gh run view "$RUN_ID" --log-failed
```

Read **every line**. Note each failure's file, line and message.

## Step 2 — 📖 Read the CI workflows

1. Read **every** file in `.github/workflows/` (`ci.yml`, `ci-windows.yml`, …), every job and step.
2. The core job runs `make lint → make test → make build`, but CI also runs: Shipwright validation (`npm run test:shipwright` in `vscode-extension`), example compile/run checks, the 🐳 Docker web-compiler test (`src/toolchain/webcompiler/`), the `rust` job (fmt, clippy, `cargo test --workspace`, the differential harness) and the website Playwright suite. Re-derive this list every time; ❌ trust it.
3. Note env vars, matrices and platform-only jobs (e.g. `ci-windows.yml`: run the closest local equivalent and flag the gap).

Flag extra targets beyond the 7 standard ones (e.g. `make fmt-check`): agent-pmo should consolidate them.

## Step 3 — 🍒 Low-hanging fruit first

Clear the cheap, noisy failures before the slow ones:

1. 🎨 **Formatting**: run the auto-formatters (`cargo fmt`, prettier, …).
2. 🧹 **Lint**: clippy, eslint, tsc, Osprey `--warnings-as-errors`. Fix the code pattern.
3. 🔨 **Compilation errors**.
4. 🧪 **Tests and runtime failures**: fix the source.

Run each CI command exactly as CI does. On failure, fix, re-run that step, then move on.

## Step 4 — 🔍 Review for regressions

While checks run, review the diff (`git diff origin/main...HEAD`) yourself:

- 🔒 Memory safety first: bounds, lifetimes, GC/ARC ownership, FFI.
- ⚠️ Every removed guard, error path or fallback is a suspect.
- 🚫 Test weakening is a regression: deleted or skipped tests, dropped assertions, loosened goldens, lowered thresholds, relaxed gates.
- 📢 Post confirmed regressions on TMC with file:line and owner; fix yours with a red test first.

## 🎲 CRITICAL: kill flake, cut runtime

🛑 **Flake causes the most delays.** Every intermittent failure is a bug: find the nondeterminism (timing, ordering, shared ports or temp files, wall clocks, unsynchronised threads) and remove it. ❌ reruns, ❌ "unrelated flake", ❌ longer timeouts as the fix.

⚡ Cut runtime wherever it weakens no test: parallelise, cache, drop duplicate runs, shrink sleeps into readiness waits. ❌ fewer cases, assertions or permutations.

## 📈 Leave it better (no detours)

All things being equal, and only where it costs no detour from green CI, nudge each fix toward:

- 🧹 **Leaner code:** dead and duplicated code gone, static analysis one notch stricter, code reshaped to match [AGENTS.md](../../../AGENTS.md), tools and packages current.
- ⚡ **Faster and cheaper:** profiled hot paths, shorter CI runs, smaller cloud, Supabase, GitHub and AI bills.

## Repo specifics

- 🧾 A dirty tree never excuses a skipped check. `make ci`'s clean-checkout guard only protects the `target/ci-green` stamp. On a shared tree run `make preflight` and every recipe line of `make ci` directly (`make audit`, `make _ci-contracts`, `make lint`, `make test`, `make -C src/toolchain hawk`, bank, docs-html-test, inbox, bank-app). Re-read the `ci:` recipe each time.
- 🦀 Compiler: Rust workspace in `src/toolchain/crates/`, binary `target/release/osprey`; C runtime via `make _runtime`.
- 🧪 Differential harness: `zsh src/toolchain/crates/run_test_corpus.sh [default|gc|arc]` must report `TEST_CORPUS_FAIL=0`, `TEST_CORPUS_GOLDEN_FAIL=0`, `TEST_CORPUS_GOLDEN_MISSING=0` at or above the printed golden floor. `OSPREY_TARGET=wasm32` runs it on wasm32 under Node's WASI. The must-reject ratchet is in `cargo test` (`examples_compile.rs`).
- 🐳 Docker down? `open -a Docker`, wait, then run. ❌ skipping it.

## 🛑 Hard constraints

- Fix root causes. Change a test only when you are certain it is wrong.
- ❌ suppressions (`// nolint`, `// eslint-disable`, `#[allow]`), ❌ `any` in TypeScript.
- ❌ deleting, skipping or ignoring tests; ❌ removing assertions.
- Run **every** check CI runs, heavy ones included (Docker, Playwright, coverage, format). Skip only CI plumbing with no check semantics: checkout, toolchain setup, cache restore/save, artifact upload/download.
- Stuck on one failure after 5 attempts → iMessage the user, then keep working on the rest.

## Step 5 — 📋 Report

- Every step run and its result (pass / fail / fixed), plus regressions found.
- Anything unfixed and why.
- Whether the branch is ready to push.

## Step 6 — 🚀 Commit/Push (only with `--failing`)

Once everything passes locally:

1. Commit. ❌ marking yourself as an author: only the user authors commits.
2. Push (as the `PUSH-<branch>` lock holder).
3. Monitor until it finishes; on failure, back to Step 1.

## ✅ Success criteria

- Every CI command ran locally and passed.
- No regressions or weakened tests in the diff.
- All fixes committed (and CI green, if correcting a failure).

## 🗣️ Final answer: is it CI-ready?

End with your own words, not a checklist: **are you confident this branch gets through every CI check?** Say yes or no, why, and what risk is left (flake, a platform you could not run, an unverified job). If the answer is no, you are not done: fix it, then ask again.
