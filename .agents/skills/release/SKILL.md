---
name: release
description: Drives the current branch to a live Osprey release — one captain, PR, local CI racing remote CI, root-cause fixes, squash merge, adversarial release review — looping until the review finds no regressions, then tags and verifies the published release. Use when the user says "release", "ship a release", "get a release live", or "cut a release".
---

🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Release

```
/submit-pr (captain, FREEZE, push, PR, race CI to green) → squash merge
   → release-review → regressions? → fix → back to /submit-pr
                    → clean?      → tag → verify-release
```

🛑 **Don't stop until the release is live and verified.** Red CI, a failed review or a broken publish is the next fix.

🛑 **ILLEGAL release:** one shipping a known regression, or whose `/release-review` against the previous tag was skipped, partial, or run on any commit but the one tagged. Also illegal: tagging past a reviewer's open `FAIL`/`BLOCK` or an unfinished assigned review. Only the agent that raised a `BLOCK` clears it, on TMC; the captain ❌ self-clears, and a silent reviewer is pinged and replaced, never skipped.

🛑 **NO RELEASE WITHOUT OFFICIAL SIGN-OFFS ([RELEASE-SIGN-OFF]).** No merge and no tag until **every agent currently working on this repository on TMC** has officially signed off. **Always at least 2 sign-offs:** with fewer than 2 agents, at least one pi (`zai/glm-5.4`) must review and sign off as well.
- A sign-off is `SIGN-OFF release <name> PASS @ <SHA>` on TMC, after that agent's own review of the diff, including any UI it changes. The captain relays a pi's verdict word for word.
- Before the tag, each signer also writes that line as a comment on the commit: `gh api repos/Nimblesite/osprey/commits/<SHA>/comments -f body='SIGN-OFF release <name> PASS @ <SHA>'`, with the whole SHA. A pi signs as `OspreyPi1`: the check reads only names like that. Before you push the tag, run `COMMIT=<SHA> REPO=Nimblesite/osprey osprey scripts/ci/release-signed.py --run --quiet`: it must end in `, 0 failed`. The first job of `release.yml` reads the comments (`scripts/ci/release-signed.py`): fewer than 2 names, or one whose last word isn't `PASS`, and nothing is built or published. One comment signs for one name; any other line that signs, fails or blocks a release stops it, however it is spelled or edited, until its name signs again (nobody's name: until the comment is deleted). All agents post from one account, so the names are taken on trust. ❌ writing another agent's line.
- 🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨 **All agents are the gate.** Whoever signs off is officially RESPONSIBLE, together with the author and the captain, for every regression and every weakened verification in that SHA: deleted, skipped or loosened tests, dropped assertions, lowered thresholds, lost proofs, a formal verification score that counts a model or a test ([CORRECT-BY-CONSTRUCTION]). So check for both before signing; the sign-off says you did.
- Before signing, run `make _code-rules` and judge every `READ` line: the answer or the input of that test changed, and no parser knows whether the new one is right or as hard ([CI-CODE-RULES]). A wrong one is a `FAIL`.
- One that gets out: every signer helps find it, pin it with a test and fix it before any other work, and the release report names who signed.
- It counts only for that SHA: a new commit needs every sign-off again. `FAIL`, silence, an ACK or green CI is not a sign-off.
- Every review finding ends in a fix SHA or a stated reason, never ignored. The captain lists the sign-offs in the release report.
- A silent agent is pinged after 15 minutes; after 15 more it is marked `absent` and a pi reviews and signs off in its place.

## 🛑 Hard rules (broken → fix it at once, keep going, list it in the report)

1. **ONE captain:** whoever holds the TMC lock `captain:osprey` (`/submit-pr` step 0). ❌ claiming captain by message.
2. **ONLY the captain pushes, and FREEZE** holds until the tag is out, not just until the PR is green.
3. **[CI-PHASES] first** ([CI rule](../../rules/ci.md)): a broken phase or a run over 20 minutes is fixed before anything else.
4. **[TMC-SYNC](../../../AGENTS.md):** read TMC every 5 minutes in a loop; joining mid-way → read the captain's plan, claim an `open:` job, start now; report each step to the captain, move only on its `GO`.

## 1. `/submit-pr`

Captaincy, freeze, push, PR and local CI racing remote CI to green. The captain keeps `captain:osprey` through step 5.

## 2. Squash merge on green

Only with every sign-off on the PR's last commit ([RELEASE-SIGN-OFF]): `gh pr merge <pr> --squash --delete-branch`, then `git checkout main && git pull`. ❌ red, pending or skipped checks; ❌ admin overrides.

## 3. `/release-review`

Hostile review of `main` HEAD against the last tag. Split the files across agents; the captain reviews the riskiest itself. Each confirmed regression blocks the tag.

## 4. Loop or tag

- **Regressions:** branch off `main`, fix each with a pinning test, back to step 1.
- 🔑 **Grants before the tag ([RELEASE-GRANTS-FIRST]):** every package this release will publish must already have a live GitHub Actions grant for `publish-packages.yml`. Check two things: the last `publish-packages.yml` run has no `ci.grant` failure still unresolved, and every package new since the last tag has been granted. One missing → iMessage the owner its settings link once, tested ([USER-ACTION-IMESSAGE]), and **❌ do not tag** until the grant is confirmed. ❌ tagging on a known-red `packages` job.
- **Clean on the exact HEAD, with every sign-off ([RELEASE-SIGN-OFF]) on it:** bump from `gh release view --json tagName -q .tagName` (minor for features, patch for fixes), `git tag vX.Y.Z && git push origin vX.Y.Z`. Can't push tags, as in a cloud session → start `release.yml` on `main` with the new tag, and it tags main's HEAD and releases it ([RELEASE-DISPATCH], `scripts/ci/tag-release.py`). Watch `release.yml`; fix reds at the root as in `/submit-pr`.
- 📦 **Every channel ships or the release failed:** GitHub Release, Homebrew, Scoop, Marketplace, Open VSX, website with its Wasm playground and every Osprey package changed since its last publish (`packages` job → `publish-packages.yml` on main). `release.yml`'s `smoke` job proves each from its public endpoint; red smoke is a failed release. `@osprey` versions publish without an approval: ❌ ask the owner for one.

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

- One branch, one worktree. Commit every step; in the freeze only the captain pushes. ❌ kill VS Code processes.
- Pi: ALWAYS `zai/glm-5.4`. You launched it, you own its output: review every line and fix whatever it breaks.
- Report: captain, sign-offs (name, SHA), PR, pushes (count, why), merge commit, review verdict, tag, release URL, issues verified, closed issues removed from the plan index (the step 6 check printing nothing).
