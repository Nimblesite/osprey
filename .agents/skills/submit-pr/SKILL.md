---
name: submit-pr
description: Opens or updates the pull request for the current branch once /ci-prep has it green, with a description written only from the diff, then drives it to merge. Use when the user asks to submit, create, or open a pull request.
---
<!-- agent-pmo:74cf183 -->

# Submit PR

🎯 A PR whose description matches its diff, green CI, merged. Everything except the write-up is [/ci-prep](../ci-prep/SKILL.md). 🤝 **Every step starts and ends with a TMC post; no agent moves on until all agree.**

## Step 0 — 🤝 Plan on TMC

[/ci-prep](../ci-prep/SKILL.md) Step 0, plus: announce the PR, agree who holds `PUSH-<branch>`, what lands first and when the tree freezes.

## Step 1 — ✅ /ci-prep

Run [/ci-prep](../ci-prep/SKILL.md) to the end, unless the CI checks already passed on this `HEAD`. 📢 Post the green `HEAD`.

## Step 2 — 📝 Write up the diff

1. `git fetch origin main && git diff origin/main...HEAD > target/pr-diff.txt`; large → read per path.
2. ✂️ Each agent posts on TMC a summary of the diff areas it owns, with test names; the lock holder assembles the body.
3. Source **only the diff** (❌ commit messages, branch names, plans) into [`.github/pull_request_template.md`](../../../.github/pull_request_template.md): **TL;DR** in one sentence; **Details** (behaviour changes, deps, removals, why each deleted test went); **How the tests prove it** (named tests and what each asserts, ❌ "tests pass").
4. Issues by number; ❌ closing keywords (`fixes #n`).

## Step 3 — 🚀 Open or update the PR

The lock holder pushes, then `gh pr create --body-file <body>` (or `gh pr edit`). 📢 Post the PR URL.

## Step 4 — 👀 Watch to green

`gh pr checks <pr> --watch`. Red → 📢 divide the failures on TMC and go back to [/ci-prep](../ci-prep/SKILL.md) Step 1. Diff changed → update the body.

## Step 5 — 🔀 Merge

🛑 **Nobody merges until every test passes.** Every check on the PR green (`gh pr checks <pr>` lists no fail, pending or skipped), then `gh pr merge <pr> --squash --delete-branch`. ❌ admin overrides, ❌ `--auto` on red, ❌ weakened tests or gates. GitHub enforces the root `CI` check (ruleset `Main`, no bypass actors). 📢 Post the merge commit, release the lock, unfreeze.

## ✅ Success criteria

- /ci-prep green on the pushed `HEAD`; the body matches the diff and names its tests.
- PR merged; every agent saw each step on TMC. Report the PR URL and merge commit.
