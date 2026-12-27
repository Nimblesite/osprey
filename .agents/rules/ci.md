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

Three phases, each once — ❌ mixing them:

1. **Build + check** — lint, format check, static analysis; cache the build; all valid Osprey programs build no red
2. **Test** — every test once, with coverage
3. **Coverage check** — gate collected reports against `coverage-thresholds.json`; ❌ running tests

- ⏱️ **[CI-PHASES] budget:** each test job ≤ 15 min, whole run 15–20 min. Over 20 → investigate CI speed before anything else. Slow suite → split it (matrix, shards), ❌ more time

- ❌ weakening gates (rulesets, job `if:`, timeouts) or merging red — fix the code. Sole required check: root `CI` job in `ci.yml` (`if: always()`, `needs:` every job). Other PR workflows via `uses:`. Skip with job-level `if:`, ❌ `paths:` filters
- 🔐 **Supply chain ([CI-SUPPLY-CHAIN]):** every third-party action is pinned to a full commit SHA with its version in a comment (`actions/checkout@<sha> # v7.0.1`), ❌ tags or branches; every workflow has a top-level `permissions:` block, and the pull-request workflows grant `contents: read` only. `scripts/ci/workflow-supply-chain.test.mjs` fails on either
- Releases depend on `make audit` of their exact SHA; scanner failure = release failure
- `dependabot-upgrades` = permanent staging ([GITHUB-DEPENDABOT]). ❌ delete, retarget or change its process without user authorization
- 🔒 **The formal verification score counts only correct-by-construction code ([CORRECT-BY-CONSTRUCTION], [PROOF-COVERAGE]).** ❌ a proof-based check, a test or an explanatory proof in the percentage. Each project's figure is measured, sits in its node of `coverage-thresholds.json` and only ratchets up; `verify-threshold-ratchet.mjs` fails a lowered figure against main. ❌ typing a figure by hand, loosening `--ratchet`, or skipping or soft-failing the step. Explanatory proofs stay out of CI
- **Entry points = commented make targets.** New features add their command and expected result to the [`Makefile`](../../Makefile)
