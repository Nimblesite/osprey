# CI enforces the 17 rules: state at the stop (2026-12-29 07:08 UTC)

Branch `fix/release-blockers`, PR 970, my last push `c4b27f88`. Nothing is uncommitted, so there is no patch.
"Attacked" = the old auditor's plants of rounds 1 to 4 are refused. Nobody has attacked the fixes for round 5 yet.

| # | Rule | State |
|---|---|---|
| 1 | MutantKit in CI on every proof | OPEN. The MutantKit thread owns the job; no workflow runs MutantKit yet |
| 2 | WEAK claims | OPEN. Comes with row 1 |
| 3 | Never skip or delete a test | Check in CI (`make _code-rules`). Round 5 items 1 and 2 fixed in c4b27f88, not attacked |
| 4 | No test that can't fail | Check in CI, attacked |
| 5 | owed.txt lines never leave | Check in CI, attacked |
| 6 | Each kernel change brings an attack test | Check in CI (`scripts/proof/kernel-change.mjs`). Round 5 item 3: test written (`tests/forged.ospml`), not attacked. The run over the whole kernel is NOT finished, see below |
| 7 | Never judge source by its text | Check in CI, attacked |
| 8 | Never add scores together | Check in CI, attacked. The score tool itself is deleted |
| 9 | A release needs two agents' sign-off | Check in CI (`scripts/ci/release-signed.py`), attacked |
| 10 | Functions < 20 lines, files < 500 | Check in CI, attacked. RED on the branch, see below |
| 11 | Test jobs ≤ 15 minutes | Check in CI (`scripts/ci/repo-rules.py`), attacked |
| 12 | Stray root files, broken spec links | Check in CI, attacked |
| 13 | No build output in git | Check in CI, attacked |
| 14 | Scripts in Python-flavor Osprey | Check in CI, attacked |
| 15 | 0.1 points under the duplication limit | Check in CI, attacked |
| 16 | Spec IDs have no numbers | Check in CI, attacked |
| 17 | No agent as commit co-author | Check in CI, attacked |

## Not checked
- `make _code-rules` on c4b27f88 as a whole. Its own 48 tests pass, and clippy is clean. Before that commit it said 62 broken: all but one were the Dart findings below. The other was `assertProofGraph` in `scripts/ci/ci-proof-contract-tests.mjs`, which got more questions in c4b27f88 but was not run through the check again.
- CI on c4b27f88 was pending. The last green CI is e5e4240f, which has the checks up to round 4.

## Red on the branch
- Row 10: the Dart commits 77e19b65 and a5ce1914 (`src/toolchain/crates/osprey-syntax/src/dart`: `alias_*.rs`, `constants.rs`, `parser.rs`, `parser_expr.rs`) have about 60 functions of 20 lines or more, and two tests in `alias_work.rs` that can't fail. The Dart thread was told.
- `scripts/proof/asked/asked.test.sh` was refused by row 14 (a new shell script) when I last ran `make _repo-rules`. Not rechecked.

## Row 6: what is left
`node scripts/proof/kernel-change.mjs target/release/osprey --each src/osprey/examples/proof/kernel` takes each check out of the kernel and sees whether a test fails. It answered about 135 of 574 when I stopped it (roughly 6 minutes on 4 cores, after about 10 minutes of building the list): `kernel-each-partial.txt`. In that file `true` = a test fails (good), `false` = NO test fails, `undefined` = the changed kernel didn't compile.
- 19 answers are `false`: each needs a test, or a reason why it can't be reached. 16 are `undefined`.
- Judged unreachable or redundant by reading, not by a tool: telescope `count > 0`, `remaining > 0`, `remaining == 0`; inductive `occurrenceHead` arity, `distinctNames` of formers and constructors; natural `byteLength > 0`; structure-eta and reduce `!…Reflexive`, raw metadata bounds; infer `proofTypes` right side; term `instantiateLevels` `isEmpty params`; term `mentioned … above`.

## Old debt, stopped from growing by comparing with the base
Files over 500 lines 194, scripts that aren't Osprey 372, jobs over 15 minutes 25, files with inline scripts 15, wrapped-data files 2 (counted earlier in the day). Code rules, from the last run: long functions 6368, skipped tests 25, hollow tests 16, hollow assertions 72, text probes 82, unreadable files 4. 17 older commits have agent co-authors.

## CI time, one run each
Trigger to end: 42.6 minutes before (72dd1027), 39.2 after (e5e4240f). First to last job: 34:00 before, 35:46 after. Job minutes: 545.8 before, 590.1 after. "CI contracts": 120 s before, 214 s after. Longest job: 1461 s before, 1284 s after. Not all of the difference comes from these checks: runs vary, and other threads pushed in between.

## For whoever goes on
- Mutation scores: "Add mutation scores to coverage thresholds" owns `scripts/ci/verify-threshold-ratchet.mjs`.
- The old auditor's plants: `/mnt/project-files/osprey/audit/attacks/`.
