---
name: submit-pr
description: Takes the push captaincy, pushes the branch, opens or updates its PR, then races the PR's CI with the same jobs run locally and fixes every red at its root before CI reports it, until the PR is green. Use when the user asks to submit, create or open a PR, and from /release.
---
# Submit PR 🚀

🔄 **[TMC-SYNC](../../../AGENTS.md):** read TMC every 5 minutes in a loop; joining mid-way → read the captain's plan, claim an `open:` job, start now; report each step to the captain, move only on its `GO`.

## 0. Captain or assist

- `lock query captain:osprey`.
  - **Held** → not captain. Send the holder "ACK <name>: <uncommitted files or none>"; take only its assignments. ❌ pushes.
  - **Free** → `lock acquire` it, reason `<branch> <PR>`, renew it at least every 5 minutes, also while watching CI (`gh pr checks <pr> --watch` in a loop that renews). Expired → the next agent takes over with the same branch and PR.
- Captain broadcasts: "PR[<branch>] captain <name>. FREEZE. Only I push. Commit locally, send SHAs." Agents ACK within 10 minutes; a silent agent's uncommitted work is committed by the captain if it passes its checks, else patched to `target/parked/`.

## 1. Push and open the PR

📝 **Docs first:** run `/update-docs` on the branch's diff and commit its fixes before every push. A behaviour change without its doc is not ready.

Captain: never from `main` (branch first); clean tree; `git push`; `gh pr create --body-file` from [the template](../../../.github/pull_request_template.md), sourced **only from the diff** (`git diff origin/main...HEAD`): TL;DR, details, and the named tests with what each asserts. Issues by number; ❌ closing keywords: issues close only after `/verify-release`. PR exists → update its body.

## 2. Race it

1. **Run the full suite locally WHILE CI runs** (`/ci-prep`), split across agents by the captain, fastest first. ❌ ever holding a push to wait for it.
2. **Every red, not the first.** Read ALL failures: `gh run view <id> --log-failed` for every failed job, plus every local red. One agent per failure, fixed in parallel; the push carries them all.
3. Each red → run only the failing test, fix the **root cause** (`/fix-bug`), rerun it, send the SHA. The captain pushes **the moment every known red is fixed**. ❌ waiting for the local suite, ❌ holding a known-red run alive.
4. Remote red local missed → teach `/ci-prep` or the `make` target to catch it.
5. Flake → reproduce it, remove the nondeterminism. ❌ `gh run rerun`, "unrelated flake", retry loops.

❌ skipped or weakened tests, raised thresholds or timeouts, lint `allow`s, `continue-on-error`, new `if:` skips.

## 3. Green

Every check green on the last push (`gh pr checks <pr>`: no fail, pending or skipped) → done. ❌ merge here: the user's call, or `/release`'s next step. Outside a release, release the lock and broadcast "PR[<branch>] green. Pushes open."

## Pi

ALWAYS `zai/glm-5.4`. You launched it, you own its output: review every line and fix whatever it breaks.
