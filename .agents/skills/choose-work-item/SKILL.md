---
name: choose-work-item
description: Picks and claims the next Osprey work item from docs/plans and GitHub issues. `easy` takes low-hanging fruit (nearly finished plans, small community issues, docs); `hard` takes the highest-impact fundamental work others wait on (refactors, AST changes, rebuilds, deep bugs). Use when the user says "choose work item", "what next", "pick an issue", "next task", or from the factory skill.
argument-hint: "easy | hard"
---

🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Choose work item

`/choose-work-item easy` or `/choose-work-item hard`. With no argument, use `hard`.

🛑 **Choose, don't ask.** Pick one item, claim it, report it in one line. ❌ shortlists for the user.

## 0. One branch first

🛑 **All work goes on a SINGLE feature branch, merged before you choose.** Skip only if a factory run did this already this session.

1. **Find loose work:** `git status --short`, `git stash list`, `git branch --no-merged HEAD`, `git branch -r --no-merged HEAD`, and open PRs from `gh pr list --author @me`.
2. **Pick the branch:** the current feature branch; on `main`, create one (`git switch -c <topic>`).
3. **Merge it all in:** commit uncommitted files (explicit paths; another agent's files only after its TMC owner commits them or ignores a 10-minute deadline), `git stash pop` each stash and commit it, `git merge` each unmerged branch. Resolve conflicts by keeping both changes' intent; build after each merge.
4. **Push and prune:** push, or during a freeze let the captain push ([CI-PUSH-LOCK](../../../docs/plans/delivery/ci-reliability.md)), then delete every branch now merged into it, local and remote (`git branch -d`, `git push origin --delete`), and close their superseded PRs with a comment naming the branch that carries them.

## 1. Gather candidates

🗺️ **Read the backlog, [`docs/plans/README.md`](../../../docs/plans/README.md), first ([PLAN-MAP]).** It orders the workstreams, shows which issue is the root of each cluster and names each plan's issues. Take the highest workstream with unclaimed work; inside it, a root issue comes before the issues it blocks.

```sh
gh issue list --repo Nimblesite/osprey --state open --limit 200 \
  --json number,title,labels,author,createdAt,comments,reactionGroups,body
grep -c '^\s*- \[ \]' docs/plans/*/*.md        # open items per plan (ticked ones are done, awaiting verify-release)
```

An open issue the map does not list is new: add it to its workstream in the map and to its plan's **Open issues** line before you choose.

Then check Too Many Cooks (`status`): drop anything another agent has locked or named in a recent message.

Candidates also come from the [factory's quality goal](../factory/SKILL.md#-goal-higher-software-quality): dead or duplicate code, lax lints, doc drift, unanswered issue sentiment, slow paths or CI, avoidable spend, stale packages, coverage or mutation gaps, code that could be generated from a proof, emitted IR with no proof, models that prove nothing about real code ([CORRECT-BY-CONSTRUCTION]), UI/UX defects, unclear docs, stale SEO metadata.

## 2. Filters (both modes)

- **Stabilization mode** ([AGENTS.md](../../../AGENTS.md)): harden what exists. ❌ new features, unless the user asks for one or a plan already commits to them and the item finishes that plan.
- **Safety first:** an open memory-safety or security issue, or a `showstopper`/`critical` label, beats everything in either mode.
- ❌ items that need another repository (Osprey Native, osprey-packages, Perception, osprey-ai, flosprey, osprey-examples) to change first; message that repository's agent instead. Their plans: [docs/plans/README.md](../../../docs/plans/README.md#plans-in-the-split-repositories-plan-map-split).
- ❌ items already fixed: reproduce on `main` HEAD first (a quick `osprey` run or the issue's own repro). Fixed but open → comment the evidence, leave it for `verify-release`.

## 3. Score

### `easy`: low-hanging fruit

Highest first:

1. **The map's [quick wins](../../../docs/plans/README.md#quick-wins-easy-mode)**, then plan sections with three or fewer open items, each small.
2. **Community issues:** author is not `MelbourneDeveloper` or a bot, with a clear repro or request and a small, local fix (one area, under ~200 lines).
3. **Docs:** a wrong, stale or missing page, a dead link, or a spec that no longer matches the code (`/spec-check`).
4. **Small bugs:** a `bug` with a one-file repro and an obvious owner module.

Tie-break: oldest community issue first, then the most 👍.

### `hard`: highest impact

Highest first:

1. **Blockers:** the root issue of the highest workstream in the map's [order of attack](../../../docs/plans/README.md#order-of-attack), or any issue or plan item that other issues, plans, agents or users are waiting on. Count references (`gh search issues "#<n>" --repo Nimblesite/osprey`), "blocked by" lines in plans, and requests on TMC.
2. **Fundamental language hurdles:** AST or type-checker changes, deep codegen or runtime bugs, compiler refactors, rebuilds of a broken subsystem, more code generated from proven definitions, more emitted IR proved ([CORRECT-BY-CONSTRUCTION]).
3. **Wide reach:** affects every flavor or every target, or every program that uses a common feature.

Tie-break: the item that unblocks the most other items, then the most 👍 and comments.

## 4. Claim

- GitHub issue: `gh issue edit <n> --add-assignee @me` and a comment: "Working on this."
- Plan item: append `(in progress)` to the item and commit it.
- TMC: `lock` the files you expect to touch and message every active agent: "Taking <item>."

## 5. Report

One line: the item (issue link or plan file and item), the mode, and why it won. Then start it: bugs go through `/fix-bug` (test first), the rest straight to work. Mid-item, run only its own test or repro; when it is done, run once the tests related to the touched code. ❌ `make ci`, `make test` or whole-repo suites mid-item: they run in `/submit-pr`, alongside CI. Done means tested and committed: ✅ tick the plan item `- [x]` with the commit SHA in that same commit (add the item first if the work had none; ❌ deleting it, `verify-release` does that) and comment the SHA on the issue. ❌ closing issues: only `verify-release` closes them.
