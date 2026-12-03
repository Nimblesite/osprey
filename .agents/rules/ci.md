---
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

- ❌ weakening gates (rulesets, job `if:`, timeouts) or merging red — fix the code. Sole required check: root `CI` job in `ci.yml` (`if: always()`, `needs:` every job). Other PR workflows via `uses:`. Skip with job-level `if:`, ❌ `paths:` filters
- Releases depend on `make audit` of their exact SHA; scanner failure = release failure
- `dependabot-upgrades` = permanent staging ([GITHUB-DEPENDABOT]). ❌ delete, retarget or change its process without user authorization
- 🔒 **Formal verification coverage only ratchets up ([PROOF-COVERAGE-RATCHET]):** the proof job holds the measured total to exactly the committed floor and `verify-threshold-ratchet.mjs` fails a floor below main's. ❌ lowering the floor, loosening `--ratchet` to `--min`, or skipping the step
- **Entry points = commented make targets.** New features add their command and expected result to the [`Makefile`](../../Makefile)
