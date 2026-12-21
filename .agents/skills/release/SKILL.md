---
name: release
description: Drives the current branch to a live Osprey release — one captain, PR, local CI racing remote CI, root-cause fixes, squash merge, adversarial release review — looping until the review finds no regressions, then tags and verifies the published release. Use when the user says "release", "ship a release", "get a release live", or "cut a release".
---

# Release

```
/submit-pr (captain, FREEZE, push, PR, race CI to green) → squash merge
   → release-review → regressions? → fix → back to /submit-pr
                    → clean?      → tag → verify-release
```

🛑 **Don't stop until the release is live and verified.** Red CI, a failed review or a broken publish is the next fix.

🛑 **ILLEGAL release:** one shipping a known regression, or whose `/release-review` against the previous tag was skipped, partial, or run on any commit but the one tagged. Also illegal: tagging past a reviewer's open `FAIL`/`BLOCK` or an unfinished assigned review. Only the agent that raised a `BLOCK` clears it, on TMC; the captain ❌ self-clears, and a silent reviewer is pinged and replaced, never skipped.

## 🛑 Hard rules (broken → fix it at once, keep going, list it in the report)

1. **ONE captain:** whoever holds the TMC lock `captain:osprey` (`/submit-pr` step 0). ❌ claiming captain by message.
2. **ONLY the captain pushes, and FREEZE** holds until the tag is out, not just until the PR is green.
3. **[CI-PHASES] first** ([CI rule](../../rules/ci.md)): a broken phase or a run over 20 minutes is fixed before anything else.
4. **[TMC-SYNC](../../../AGENTS.md):** read TMC every 5 minutes in a loop; joining mid-way → read the captain's plan, claim an `open:` job, start now; report each step to the captain, move only on its `GO`.

## 1. `/submit-pr`

Captaincy, freeze, push, PR and local CI racing remote CI to green. The captain keeps `captain:osprey` through step 5.

## 2. Squash merge on green

`gh pr merge <pr> --squash --delete-branch`, then `git checkout main && git pull`. ❌ red, pending or skipped checks; ❌ admin overrides.

## 3. `/release-review`

Hostile review of `main` HEAD against the last tag. Split the files across agents; the captain reviews the riskiest itself. Each confirmed regression blocks the tag.

## 4. Loop or tag

- **Regressions:** branch off `main`, fix each with a pinning test, back to step 1.
- **Clean on the exact HEAD:** bump from `gh release view --json tagName -q .tagName` (minor for features, patch for fixes), `git tag vX.Y.Z && git push origin vX.Y.Z`. Watch `release.yml`; fix reds at the root as in `/submit-pr`.
- 📦 **Every channel ships or the release failed:** GitHub Release, Homebrew, Scoop, Marketplace, Open VSX, website with its Wasm playground and every Osprey package changed since its last publish (`packages` job → `publish-packages.yml` on main). `release.yml`'s `smoke` job proves each from its public endpoint; red smoke is a failed release. New package versions wait for the owner's registry approval: iMessage the receipts once, together.

## 5. Unlock

Release green → release `captain:osprey`; broadcast "RELEASE[<branch>] vX.Y.Z live. Pushes open, branch off main."

## 6. `/verify-release`, then clear the plan index

🛑 **The release is not done while [the plan index](../../../docs/plans/README.md) or any plan still lists a closed issue.** After `/verify-release` closes the issues it proved:

```sh
comm -12 <(grep -rhoE 'osprey/issues/[0-9]+' docs/plans | grep -oE '[0-9]+$' | sort -u) \
         <(gh issue list --state closed --limit 5000 --json number -q '.[].number' | sort -u)
```

It must print nothing. For each number it prints: delete the issue from `docs/plans/README.md` and from its plan's **Open issues** line, delete its verified `- [x]` items, delete a plan whose last item went and its row in the index, then refresh the index's `Snapshot:` line (date, version, open-issue count). Commit, send the captain the SHA, rerun until empty.

## Rules

- One branch, one worktree. Commit every step; only the captain pushes. ❌ kill VS Code processes.
- Pi: ALWAYS `zai/glm-5.4`. You launched it, you own its output: review every line and fix whatever it breaks.
- Report: captain, PR, pushes (count, why), merge commit, review verdict, tag, release URL, issues verified, closed issues removed from the plan index (the step 6 check printing nothing).
