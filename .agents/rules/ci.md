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
- 🧾 `make _repo-rules` checks files, workflows and commits against `AGENTS.md` ([CI-REPO-RULES]). Old debt may stay; new or worse debt fails, no exceptions list ([CI-RULE-DEBT])
- 🔬 `make _code-rules` parses Rust, TypeScript, Osprey and C ([CI-CODE-RULES]). ❌ Skip, hollow out, rename away or delete a test, ❌ search source text for code, ❌ new functions ≥ 20 lines. A test may go only once every shipped function it calls is gone, not renamed. Details: [`osprey-code-rules`](../../src/toolchain/crates/osprey-code-rules/src/lib.rs)
- 🕳 Reviewers judge what it can't: is each claim right, is each test listed as `READ` as hard as before (the two release signers decide), hidden tautologies, skips decided by outside values, searches for plain words, TypeScript or Osprey tests no job runs. Only MutantKit shows that a test notices changes
- 🎯 New feature → its command and expected result in the [`Makefile`](../../Makefile)
