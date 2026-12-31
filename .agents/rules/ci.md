---
trigger: glob
description: "CI and make targets"
globs: ".github/**, Makefile, scripts/**, **/Makefile, **/*.mk"
paths:
  - ".github/**"
  - "Makefile"
  - "scripts/**"
  - "**/Makefile"
  - "**/*.mk"
---

# CI and make targets

- 🚨 [What makes a proof real](../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)
- 🏗 Three phases, each once, ❌ mixed ([CI-PHASES]):
  1. Lint, format, static analysis; cache the build; every valid program builds
  2. Every test once, with coverage
  3. Reports against `coverage-thresholds.json`, ❌ run tests
- ⏱ Test job ≤ 15 min, whole run ≤ 20. Over → fix CI speed first. Slow suite → split it, ❌ more time
- 🛡 ❌ Weaken a gate (rulesets, `if:`, timeouts), ❌ merge red
- ✅ One required check: root `CI` in `ci.yml` (`if: always()`, `needs:` every job). Other PR workflows join via `uses:`. Skip with job-level `if:`, ❌ `paths:`
- 🔐 Pin actions to a full commit SHA, version in a comment. Top-level `permissions:` everywhere, only `contents: read` on PRs ([CI-SUPPLY-CHAIN])
- 🔎 Release needs `make audit` on its exact SHA. Scanner failure = release failure
- 🌿 ❌ Delete, retarget or change `dependabot-upgrades` unless the user says so ([GITHUB-DEPENDABOT])
- 🧮 [Proof scores and ratchet](../../docs/specs/tooling/ProofGuard.md#the-ratchet-proof-guard-ratchet): nothing measures them until MutantKit's job is in. ❌ Lower or delete a recorded figure or an `ir_proved` entry
- 📖 ❌ Explanatory proofs in CI
- 🧾 The rules of `AGENTS.md` that files, workflows and commits show are held by `make _repo-rules` ([CI-REPO-RULES]). Old debt (long files, scripts in other languages and inside build files, slow jobs, data that hides a program) is measured here and on `main`: new or worse debt fails, and there is no list to put it on ([CI-RULE-DEBT])
- 🔬 Rules about code are held by `make _code-rules` ([CI-CODE-RULES]), which parses Rust, TypeScript, Osprey and C: no skipped, hollow or deleted test, no search of source text for code, no new function of 20 lines or more. Each test is compared with the base by its name: it must still be there, in a file that Cargo compiles, and ask as much, by itself or through its helpers. A test that asked about a function's answer itself still does: `check(9).map(|_| 10) == 10` holds whatever `check` answers. A question counts where the test surely asks it: not in an `async` block, an iterator or a generator that nobody awaits or drives, not after `?` in a closure, not under a `cfg` that is off. An assertion counts only by the language's own name, which the tests neither define, take in from elsewhere nor write to. A function in an object is handed on, not run. A macro of the tests is read as a function. One with several arms, a `return`, or a question in a `$(…)` can't be read, so it stays as it is. An answer is compared with the right one, not with another answer of the same function. A test may go only once every shipped function that it calls has gone, not been renamed
- 🕳 What no parser can settle, so reviewers must: whether a claim is the right one, whether the new answer or input of a test that the report lists as `READ` is as hard as the old one (the two who sign the release decide), a tautology that takes maths to see, a skip that a value from outside decides, a search for a plain word (`== "println"`), and whether some job runs a TypeScript or Osprey test file. MutantKit, not this check, shows that a test notices changes
- 🎯 New feature → its command and expected result in the [`Makefile`](../../Makefile)
