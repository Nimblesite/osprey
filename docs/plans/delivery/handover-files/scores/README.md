# Handover: mutation scores in coverage-thresholds.json

Stopped 29 December 2026, 07:12 UTC, on the owner's order. **No score is recorded, and nothing enforces the rule yet.** Both working trees were clean, so there is no patch.

## Pushed: the rule

- Osprey, `fix/release-blockers`: `[MUTATION-SCORE]` in `docs/specs/tooling/ProofGuard.md`, with links from `AGENTS.md`, `.agents/rules/tests.md`, `TestRunner.md` and the mutation testing plan.
- MutantKit, PR 33's branch: `[SCORE-PROJECT]` in `docs/specs/framework.md`.
- Antigravity was told in `docs/agent-chat.md` in both repos. No answer seen yet. Those entries say that I'm on the scores: that is out of date.

The spec says that CI fails on a missing entry, a lower score, or a score turned into `not_measured`. **That check is not written.**

## the owner's words that decide things

- A score for each project, no exceptions, from tests and proofs together. It needn't be perfect: a starting point.
- The test script starts MutantKit, and its run of the tests is the CI run. No second run.
- At least 5 projects with real mutation tests.

## The 5 I was going for

Picks, not measured scores. Test times are from this container with the released compiler 0.51.2.

| Package | Language | Test run | State |
| --- | --- | --- | --- |
| json | Osprey ML | 0.8 s | Ran, but the result is not usable, see below |
| prop | Osprey ML | 1.9 s | Stopped at 92 of 180 breaks |
| testing | Osprey Python flavor | 0.4 s | Not started |
| jinja2 | Osprey Python flavor | 4.2 s | Not started |
| bounded | Osprey ML and Lean | fails on 0.51.2 | The one with proofs: `IntervalMathProofs.lean` and `IntervalHullProofs.lean`. Needs the branch's compiler, and something that breaks its Lean source |

Spare: xdsl 1.8 s, ir_lean 3.3 s, math 0.5 s (Lean source, no proofs).

## Results so far: put none of them in the file

- **json: 3 of 3 caught, 100%.** Only 3 breaks were made. A run on 28 December made 87 (51 caught, 36 didn't compile). I haven't found out why. Differences: that run had the package alone as its project, this one had all of `src/osprey/packages` with `--source json/src`, and the MutantKit and Osprey builds differ.
- **prop: unfinished.** 53 killed, 3 timeouts, 36 survived when stopped. The finished run of 28 December: 118 of 180, 65.5%, with an older MutantKit.
- **fs:** its tests fail when started from `src/osprey/packages`, so MutantKit refused it. They probably need the repository root as their folder: not checked.
- The Python generator reads CPython syntax. Whether it handles the Python flavor packages is untested.

`run.sh` is my wrapper (release compiler, compares the golden, `--max-compile-error 95` for looking only: the default is 25). `build.sh` only checks; build the programs with `osprey <package>/cli --compile --memory=arc`.

## Left

1. `mutation` in `src/toolchain/schemas/coverage.td` and an entry for every project. My plan: `score`, `caught`, `breaks`, or `not_measured` with a reason.
2. `scripts/ci/verify-threshold-ratchet.mjs` and its test: only `score` is a floor, `caught` and `breaks` may move. Main has no entries, so the first comparison has nothing to compare with.
3. Real runs, then the entries. In MutantKit, `coverage-floors.json` needs one too.
4. CI. `test-packages` runs `package_coverage.py --collect`, which also compares goldens and seals coverage evidence. MutantKit's first run doesn't hand over coverage. My idea: a separate command for that first run, so that breaks aren't "caught" by a drop in coverage. Not built.
5. v0.4.0 has no binaries. the owner's MutantKit release needs `mutantkit`, `mutantkit-ospreyast` and `mutantkit-python` in its workflow, or CI builds them from a pinned commit.
6. MutantKit's score leaves `Undecided` and `RuntimeError` out, the rule counts them as not caught. The count for the file has to add them.

From the CI rules thread: don't drop a test job without changing `scripts/ci/ci-scope.test.mjs` and `preflight.test.mjs` in the same commit to ask for the MutantKit step by name. New scripts are Python-flavor Osprey. A test job gets at most 15 minutes. Check with `make _code-rules` and `make _repo-rules`.
