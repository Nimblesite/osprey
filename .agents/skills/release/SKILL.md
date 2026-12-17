---
name: release
description: Drives the current branch to a live Osprey release — CI prep, adversarial release review, PR, CI babysitting with root-cause fixes, squash merge, tag and verification, with an adversarial review at every step, before and after the merge — looping until no review finds a regression. Use when the user says "release", "ship a release", "get a release live", or "cut a release".
---

# Release

```
ci-prep → 🔍 branch → submit-pr → CI, fix root causes → 🔍 every fix
   → squash merge on green → 🔍 main + its deploy → tag → 🔍 the published release
🔍 finds a regression, at any step → fix its root cause → back to ci-prep
```

🛑 **Don't stop until the release is live and verified.** Red CI, a failed review or a broken publish is the next fix, not a stopping point.

🛑 **Review at EVERY step, before the merge and after it.** Merging is releasing: `main` deploys and publishes as soon as it moves, so a first review after the merge reviews what users already have. One clean review never excuses the next.

| 🔍 When | What to review | Blocks |
|---|---|---|
| Before the PR (step 2) | the whole branch against the last tag | the PR |
| After every later commit (step 4) | that commit and everything it touches | the merge |
| After the merge (step 6) | `main` `HEAD` against the last tag, and the deploy it started | the tag |
| After the tag (step 7) | the published artifacts and the live services | calling it released |

🛑 **ILLEGAL release:** one that ships a known regression, or one whose `/release-review` against the previous tag was skipped at any step, partial, or run on files other than the ones merged and tagged.

### 1. `/ci-prep`

Skip only if the diff is docs-only or `make ci` passed on this exact HEAD; say why in the PR body.

### 2. `/release-review`

A full review of the branch `HEAD` against the last tag, before anything is merged. Each confirmed regression is a release defect: fix its root cause on this branch with a pinning test, and go back to step 1. Clean → write down the reviewed SHA.

### 3. `/submit-pr`

Update the body if the PR exists. ❌ closing keywords (`fixes #n`): issues close in step 7 only.

### 4. Watch CI, fix root causes

- **You are release captain.** On Too Many Cooks, `lock` `branch:<name>` and message every active agent: "Release in progress on <branch>. I hold the push lock. No pushes without my go." Each must acknowledge. If one pushes, revert its push.
- 🛑 **The captain has full authority and never waits.** Give every agent one deadline (10 minutes) to commit its own paths or say exactly when it will. Past the deadline, a silent or stalling agent is out: kill its processes (never VS Code), then take over its uncommitted work. Commit what passes its checks with explicit paths; save the rest as a patch under `target/parked/` and restore those files. A dirty tree, a silent agent or another agent's gate run is never a reason to stop. Tell the user afterwards.
- **Enlist them:** one failing job or fix per agent, file-locked, reported on TMC. They commit locally and send you the SHA; you review, batch and push, once per CI run.
- Watch with `gh pr checks <pr> --watch`. On failure: `gh run view <id> --log-failed`, then fix the **root cause** via `fix-bug`. ❌ reruns, skipped or weakened tests, raised thresholds, lint `allow`s, `continue-on-error`.
- 🛑 **Never ignore a flake.** It's a bug: remove the nondeterminism before merging. ❌ "unrelated flake".
- 🛑 **CI has three phases:** (1) checks (format, analysis, lint, build, cached) → (2) tests with coverage, in parallel on that build → (3) coverage checks. If a phase is mixed or missing, fix the workflow first.
- 🛑 **Any commit after the reviewed SHA is unreviewed**, CI fixes included: review `git diff <reviewed>..HEAD` and what it touches, then write down the new SHA. A change too wide for that → back to step 2.
- When green, release the lock and tell agents pushes are open.

### 5. Squash merge on green and reviewed

Merge only when every check is green **and** the PR's head is the reviewed SHA on top of the current `main` (behind → update the branch, then step 4 again). `gh pr merge <pr> --squash --delete-branch --match-head-commit <reviewed>`, then `git checkout main && git pull`. ❌ merging red, pending or skipped checks; ❌ admin overrides.

### 6. `/release-review` again, then tag

- **Review `main` `HEAD`** against the last tag: the squash, plus anything that landed on `main` beside it. Start from `git diff <reviewed> HEAD`: it must be empty, and any difference has never been reviewed.
- **Review the deploy:** open the run the merge started and check that no build, rollout or publish job was skipped, and that the live service reports the merged commit. A green run that skipped one deployed nothing.
- **A regression found now** is already live: fix it on a branch off `main` and go back to step 1.
- Tag only once this review is clean too.
- **Tag:** bump from `gh release view --json tagName -q .tagName` (minor for features, patch for fixes only), then `git tag vX.Y.Z && git push origin vX.Y.Z`. Watch `release.yml` as in step 4.
- 📦 **Every channel ships or the release failed:** GitHub Release, Homebrew, Scoop, Marketplace, Open VSX, website, web compiler and **every Osprey package changed since its own last publish** (`packages` job → `publish-packages.yml` on main). `release.yml`'s `smoke` job proves each from its public endpoint; a red smoke is a failed release, never a flake. Each new package version waits for the owner's reviewer approval on the registry (a passkey cosign only for a new package's workflow grant): iMessage them the receipts once, together.

### 7. `verify-release`

Then review what users really got: the downloads, packages and website of the tagged version, against the last release. A regression → back to step 1.

## Pi agents: use, never trust

Offload bounded legwork. **You own every line.**

- **Models:** `zai/glm-5.4` and `kimi-coding/k3.1-pro` only. Run `pi auth check --model <id>` first; on a 429, switch models.
- **Leash:** one file-scoped task per pi, run under `timeout`, and read its log. ❌ commits, pushes, stash/reset/checkout, threshold or gate edits, suppressions, deleting or weakening tests.
- **TMC:** it registers as `OspreyPi<N>` (repo, harness, number), locks before editing and posts its status. A silent pi, or one editing unlocked files: kill it, revert its work, relaunch narrower.
- **Review the whole diff:**
  - clippy/tsc/eslint clean;
  - no dropped cases or assertions;
  - no new `#[allow]`, `.skip`, `#[ignore]`, `eslint-disable` or swallowed errors;
  - behaviour unchanged unless it's a fix;
  - nothing outside its area.

  Fix every defect yourself. ❌ committing unreviewed pi output.
- After exit, remove its TMC registration and log the model, date and result in `~/Documents/Code/PiNotes`.

## Rules

- One branch, one worktree. Commit and push every step; only the captain pushes.
- Never kill a VS Code process.
- Report: PR, merge commit, the verdict of every 🔍 review with the SHA it covered, tag, release URL, issues verified.
