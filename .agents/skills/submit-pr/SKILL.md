---
name: submit-pr
description: Opens or updates the pull request for the current branch once /ci-prep has it green, with a description written only from the diff, then drives it to merge. Use when the user asks to submit, create, or open a pull request.
---
<!-- agent-pmo:74cf183 -->

# Submit PR

🎯 A PR whose description matches its diff exactly, green CI, merged. Everything except writing the description is [/ci-prep](../ci-prep/SKILL.md).

## Step 0 — 🤝 Plan on TMC

Follow [/ci-prep Step 0](../ci-prep/SKILL.md#step-0--coordinate-on-tmc). In addition:

- 📢 Post that a PR is going up and agree the plan with every active agent: who holds `PUSH-<branch>`, what still lands first, when the tree freezes.
- ✂️ Divide the write-up too: each agent summarises the diff areas it owns (with test names) and posts them on TMC; the lock holder assembles the body.

## Step 1 — ✅ /ci-prep

Run [/ci-prep](../ci-prep/SKILL.md) to the end. Skip it only if you've already checked the ci checks have passed

## Step 2 — 📝 Write up the diff

1. `git fetch origin main && git diff origin/main...HEAD > target/pr-diff.txt`. Large? Read it by file (`git diff --stat`, then per path).
2. Derive title and body **only from the diff**: ❌ commit messages, branch names or plans as sources.
3. Fill [`.github/pull_request_template.md`](../../../.github/pull_request_template.md):
   - **TL;DR:** one sentence.
   - **Details:** new files, behaviour changes, dependencies, removals (say why each deleted test went).
   - **How the tests prove it:** named tests, suites and gates with what each asserts. ❌ "tests pass".
4. Link related issues by number. ❌ closing keywords (`fixes #n`): issues close only after release verification.

## Step 3 — 🚀 Open or update the PR

The `PUSH-<branch>` holder pushes, then `gh pr create --body-file <body>` (or `gh pr edit` if one exists).

## Step 4 — 👀 Watch to green

`gh pr checks <pr> --watch`. Red → back to [/ci-prep Step 1](../ci-prep/SKILL.md#step-1--is-the-pr-red), with the failures divided on TMC. Update the body if the diff changes.

## Step 5 — 🔀 Merge

Green on every required check: `gh pr merge <pr> --squash --delete-branch`. ❌ merging red, pending or skipped checks; ❌ admin overrides; ❌ weakened tests or gates.

## ✅ Success criteria

- /ci-prep passed on the pushed `HEAD`.
- The body describes the diff, names the tests that prove it, and closes no issue.
- CI green and the PR merged. Report the PR URL and merge commit.
