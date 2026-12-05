---
name: factory
description: Runs unattended for a set number of hours, looping choose-work-item (easy or hard) to pick, fix, test and commit one item after another, then triggers a release of everything it finished. Use when the user says "factory", "run the factory", "work for N hours", or "grind through issues".
argument-hint: "<hours> easy | hard"
---

# Factory

`/factory 4 hard` or `/factory 2 easy`. Missing hours → 2; missing mode → `hard`.

```
one branch → set deadline → loop { /choose-work-item <mode> → do it → check once → commit → push } until deadline
            → finish or park the current item → /release
```

🛑 **Never stop early, never ask.** A failed item is parked and the loop moves on. Only the deadline ends the loop.

## 0. One branch first

🛑 **No loop starts until all work sits on a SINGLE branch.** Run the [one-branch step](../choose-work-item/SKILL.md#0-one-branch-first) of `choose-work-item` once here; each loop turn then reuses that branch.

## 1. Start

```sh
mkdir -p target/factory
echo $(( $(date +%s) + <hours> * 3600 )) > target/factory/deadline
```

Register on Too Many Cooks and message every agent: "Factory running until <time>, mode <mode>."

## 2. Loop

Each turn:

1. **Check the clock:** `[ $(date +%s) -lt $(cat target/factory/deadline) ]`. Past it → step 3.
2. **`/choose-work-item <mode>`**. Nothing left in this mode → switch to the other mode for the rest of the run.
3. **Do it.** Bugs through `/fix-bug` (failing test first). While working, run only that item's own test or repro. 🛑 ❌ suites, lints, `make ci` or check loops mid-item: they slow everything down.
4. **Check once, when the item is done:** one run of the suites and lints for the areas it touched. Fix what is red, rerun only what failed, commit. ❌ weakened, skipped or deleted tests. The full `make ci` runs once, in `/release`.
5. **Push:** follow [CI-PUSH-LOCK]: the `PUSH-<branch>` lock holder pushes; if that isn't you, send the SHAs to the holder.
6. **Record:** append one line per item to `target/factory/log.md`: item, commit SHA, outcome (`done`, `parked: <why>`).

An item that won't finish within about two hours, or that needs a decision only the user can make: commit what passes, save the rest as a patch under `target/parked/`, comment the state on the issue, unclaim it, and move on. If you are physically blocked, iMessage the user and keep going on other items.

## 3. Wrap up and release

1. Finish the current item if it is within ~30 minutes of done; otherwise park it.
2. Release your TMC locks and claims on unfinished items (`gh issue edit <n> --remove-assignee @me`, drop `(in progress)` from plan items).
3. Nothing committed this run → no release; report that.
4. Otherwise run **`/release`** and follow it to a live, verified release. The release is outside the time budget.

## Report

Two sentences: items done and parked (from `target/factory/log.md`), and the release tag and URL.
