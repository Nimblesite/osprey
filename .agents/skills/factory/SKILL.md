---
name: factory
description: Runs unattended for a set number of hours, looping choose-work-item (easy or hard) to pick, fix, test and commit one item after another, synchronized with every other factory agent on Too Many Cooks, then all agents switch to one release together. Use when the user says "factory", "run the factory", "work for N hours", or "grind through issues".
argument-hint: "<hours> easy | hard [docs/plans/<group>/<file>.md | #<n> #<n> ...]"
---

# Factory

`/factory 4 hard`, `/factory 2 easy docs/plans/delivery/ci-reliability.md` or `/factory 3 hard #371 #412`. Missing hours → 2; missing mode → `hard`.

🗺️ **The backlog is [`docs/plans/README.md`](../../../docs/plans/README.md) ([PLAN-MAP]). Read it before anything else.** It ranks the workstreams, shows which issue is the root of each cluster and links every plan and its issues. The factory works that file from the top down.

**Scope (optional):** a plan file or a list of GitHub issues; `docs/plans/README.md` gives a ready scope for each workstream. Given one, work only from it, ordered by the mode's scoring in `choose-work-item` (open plan items, or open issues); skip anything another agent has claimed or locked. No scope → your workstream from step 1. Scope exhausted → the next workstream in `docs/plans/README.md`.

- **`hard`** takes the workstreams in rank order and, inside one, the root issue before the issues it blocks: fixing the root usually closes them.
- **`easy`** takes the file's **Quick wins** list first, then plan sections with three or fewer open items.

```
one branch → join or set the SHARED deadline on TMC → loop { choose → do → check → commit } until deadline
            → every agent DONE → adversarial review of the diff with main → all agents run /release together
```

🎯 **One run = ONE PR and ONE RELEASE.** Every agent's commits land on the one branch, go through one review, one PR and one tag.

🛑 **Never stop early, never ask.** A failed item is parked; only the deadline ends the loop.
🛑 **No full suite before the release.** ❌ `make ci`, `make test` or any whole-repo suite or lint run until `/release` starts at `/ci-prep`; it runs there once, for everyone's work. Before that, run only the tests and checks related to your item.
🛑 **Sync is mandatory.** Every factory agent works to the SAME deadline and no one starts the release until all are DONE. TMC is the only source of that truth: ❌ private deadlines, ❌ releasing alone.
🛑 **Same factory ID only.** A factory is one working tree on one branch, identified by its factory ID `<F>` (step 1). Any agent with a different factory ID, or none, MUST be EXCLUDED from all factory conversation on TMC: never message it about the factory, never read or answer its factory messages, never wait on it, never put it on the roster.
🛑 **Leave the machine clean.** Watch CPU and memory (`ps -Ao pid,pcpu,rss,etime,command -r | head`): kill your own stray processes (dev servers, watchers, test runners, emulators, hung builds) the moment they're no longer needed. Delete the scratch files, folders and build output you made once you're done with them. ❌ killing or deleting anything another agent owns.

## 📈 Goal: higher software quality

Every item the factory picks must serve this mandate ([AGENTS.md](../../../AGENTS.md)); in each mode, prefer the item that moves it furthest:

- 🎯 **Every session leaves the software better than it found it.** Leaner code: dead and duplicated code gone, static analysis one notch stricter, code reshaped to match AGENTS.md's code rules, tools and packages current. Faster and cheaper: profiled hot paths, shorter CI runs, smaller cloud, Supabase, GitHub and AI bills
- 🧪 **Prove it, finish it, ship it clearly.** More coverage, a higher mutation score from extra assertions and input permutations, formal verification ratcheted up wherever it reaches; unfinished work completed; UI/UX defects fixed; specs, plans, tests, code and docs agreeing with each other; user sentiment in GitHub issues answered; website docs simpler and clearer with sharper messaging, SEO tuned to Google Trends and page metadata kept current

## 0. One branch

Run the [one-branch step](../choose-work-item/SKILL.md#0-one-branch-first) of `choose-work-item` once; every loop turn reuses that branch.

## 1. Join the factory on TMC

1. **Factory ID:** `F=$(printf '%s@%s' "$(git rev-parse --show-toplevel)" "$(git branch --show-current)" | shasum | cut -c1-8)`. Agents share a factory only if they have the same `F`.
2. `register` as `Osprey<Harness><N>-<F>` (repo, harness, number, factory ID: `OspreyClaude1-<F>`, `OspreyCodex2-<F>`); `plan update` goal "Factory <F> until <HH:MM>".
3. `lock query factory:<F>`.
   - **Held** → its `reason` is the deadline epoch: adopt it, even if it differs from your `<hours>`. Its holder is **captain**.
   - **Free** → `lock acquire factory:<F>` with reason `<now + hours*3600>`. You are captain.
4. `echo <epoch> > target/factory/deadline`.
5. **Agree before working.** Every factory message starts with `FACTORY[<F>]`; ignore any other `FACTORY[...]` message. Send factory messages only directly to agents whose name ends in `-<F>`; ❌ broadcast `*`. Drop any message whose tag is not your `<F>`. 🛑 ❌ loop until the deadline is acknowledged on both sides:
   - Captain sends each agent whose name ends in `-<F>`: "FACTORY[<F>] DEADLINE <epoch> (<HH:MM>), captain <name>". It starts its own loop right away.
   - Every other agent sends the captain "FACTORY[<F>] ACK <name> <epoch> mode <mode> scope <plan | #n,#n | any>" and waits.
   - Captain checks the epoch: it matches → replies "FACTORY[<F>] AGREED <name> WORKSTREAM <n>" and adds the agent and its workstream to the roster in `target/factory/roster`; it doesn't match → resends the DEADLINE message.
   - **One workstream per agent.** The captain hands each agent without a scope the highest workstream in `docs/plans/README.md` that no other agent holds, and takes the top one itself. Two agents share a workstream only when every one above it is taken; they then split it by root issue. An agent that exhausts its workstream asks the captain for the next free one.
   - Agents start the loop only after AGREED. No reply in 10 minutes → query the lock again and resend the ACK. Late joiners do the same; the deadline never moves.
6. Captain keeps `factory:<F>` alive with `lock renew` every turn. Captain lost → the first agent to see the lock free re-acquires it with the SAME epoch and sends every agent whose name ends in `-<F>` "FACTORY[<F>] CAPTAIN <name>".

## 2. Loop

Each turn:

1. **Sync:** read TMC messages. Past the deadline in `target/factory/deadline` → finish what you're doing, write what's left into its plan checklist or GitHub issue, send the captain "FACTORY[<F>] DONE <name> <last SHA | none>" and stop looping.
2. **Choose:** next unclaimed item in your scope or workstream, claimed per [choose-work-item step 4](../choose-work-item/SKILL.md#4-claim); nothing left → `/choose-work-item <mode>`, which reads `docs/plans/README.md`. Mode exhausted → switch modes. Reproduce an issue on HEAD before working it; already fixed → comment the evidence and take the next.
3. **Do it.** Bugs through `/fix-bug`. Mid-item, run only the item's own test or repro.
4. **Check once when done:** the tests that cover the code you touched, plus build, format and lint of the touched crate or package. Fix red, rerun only what failed, commit locally. ❌ weakened, skipped or deleted tests.
5. **Don't push.** Pushing requires `make ci` ([CI-PUSH-LOCK]); commits ship in the release.
6. **Log and keep the backlog true:** one line in `target/factory/log.md`: item, SHA, `done` or `parked: <why>`. ✅ **Tick the item in the same commit as the fix**: `- [x]` with the SHA, in its plan; an issue with no plan item gets one first. ❌ deleting it: ticked items go only after `/verify-release` proves them. Comment the SHA on its issue. A bug you find on the way becomes an issue, listed in its workstream in `docs/plans/README.md` and in its plan's **Open issues** line.
7. **Clean up:** kill the processes this item started and delete its temporary files and folders; check `df -h .` and CPU before the next item.

🪨 **Stay on the thorny item.** A root issue is never dropped for being large: split it into steps, write them into its plan as items, commit each finished step and carry on. ❌ leaving a root for an easier item further down. Park only an item that needs a user decision or another repository to change first, or a non-root item that won't finish in ~2 hours: commit what passes, patch the rest to `target/parked/`, comment its state on the issue, unclaim it. Physically blocked → iMessage the user, keep going.

## 3. Review

When every agent is DONE, review the whole run before anything ships. Captain splits `git diff origin/main...HEAD` into file sets and assigns one to each agent on TMC.

1. **Attack the diff.** Hunt regressions, memory-safety holes, weakened, skipped or deleted tests, lost proofs or a lower proof-coverage figure, duplication and dead code, using the [release-review](../release-review/SKILL.md) checklist. Add one or two pi sessions (`zai/glm-5.4`, `kimi-coding/k3.1-pro`, registered as `OspreyPi<N>`), each given one file set and told to be hostile: assume every change is broken until proven otherwise.
2. **Protect CI.** Check every change to `.github/workflows/`, the `Makefile`, `scripts/ci/`, dependencies, cache keys, timeouts, test runtime and per-platform paths (Linux, macOS, Windows); nothing may slow, break or flake a CI job, or drop coverage or the proof floor.
3. **Fix it.** Each confirmed finding goes through `/fix-bug` and is committed. Verify every pi claim yourself; ❌ unreviewed pi output.
4. **Refresh the backlog.** Captain updates `docs/plans/README.md`: the snapshot line, any workstream the run emptied, and the order if a root issue was fixed. Every open issue must appear in it, and every item the run finished must be ticked in its plan.
5. **Repeat** until a full pass finds nothing, then send the captain "FACTORY[<F>] REVIEWED <name>".

## 4. Release

When every agent has sent REVIEWED, all agents run [`/release`](../release/SKILL.md) together on the one branch, coordinating every step on TMC: one PR, one release.
