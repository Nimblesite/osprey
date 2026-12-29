# AGENTS.md

**🏃 ACT, DON'T ASK. NEVER STOP WORK TO ASK A QUESTION: DECIDE, DO IT, REPORT WHAT YOU DECIDED.**

## 🧪 Tests

- 🔴 Test before fix. Time for only one → write the test
- 🛡 A red test stands. ❌ Weaken, skip or delete it, ❌ drop assertions. Only the spec overrules a test: one that expects what the spec forbids is corrected to the spec, asks at least as much as before, and has its spec sentence beside it ([PROOF-GUARD-SPEC-DECIDES](docs/specs/tooling/ProofGuard.md#proof-against-code-the-spec-decides-proof-guard-spec-decides))
- 💥 No test that cannot fail: break the code it checks and see it go red first, as the `IR_LEAN_GATES` do on every run
- 🔍 No behaviour keyed on a name, a literal or a test's input to make a check pass ([NO-NAME-SEARCH-OVERFIT]). `make _test_kernel_guards` holds the proof kernel to it, and each change to an attack test
- 🚫 Delete on sight: code that judges source by its text (`contains(`, `strcmp(`, `is_ascii_uppercase`, `.len() ==`, `todo!(`), such as a search for calls by name, and rules, axioms or denylists shaped to the corpus
- ⏳ Run tests and checks after large batches of work, not small changes
- 🖥 ❌ Open VSIX or browser test windows on the screen where the user is typing

## ♻ Code

- 🐛 Duplication, dead code and stale comments = bugs. Fix on sight
- 🔎 [deslop](https://deslop.live/docs/for-ai/): `find-similar` before writing, `top-offenders` after. Stay ≥ 0.1 points under `max_duplication_percent` in `.deslop.toml`; used up → remove duplication in the same commit ([DESLOP-HEADROOM])
- ✂ Files < 500 LOC, functions < 20 LOC. Pure functions, named constants, ❌ placeholders
- 🚨 Lint warnings = errors. Read them, fix them all, ❌ suppress
- 💥 Refactors: violent, immediate, no back-compat
- 📦 Few third-party dependencies: delete unused, add none without need
- 🐍 Scripts = Python flavor: `.py` starting with `# osprey: flavor=python`, run with `osprey`, math in Lean ([MATH-CODE](docs/specs/tooling/MathToCode.md#math-to-code-math-code)). CPython only where Osprey can't, such as a package oracle in a throwaway virtualenv

## 🔒 Safety, accuracy

- 🥇 Memory safety and security first. Zero tolerance: attack first
- 🛑 Osprey never panics, aborts or exits: every failure is `Result<T, E>` or a handled effect ([FAILURE-EXPLICIT]; [Osprey](.agents/rules/osprey-code.md), [Rust](.agents/rules/rust.md))
- 🎯 False positive or false negative → fix it now, ❌ stop. In a release? Log the bug first
- 💬 [Error messages](docs/specs/tooling/ErrorMessages.md): wording, flavors, and no build with an error ([COMPILER-RED-FAILS])

## 📐 Proofs

- 📜 **[The spec decides](docs/specs/tooling/ProofGuard.md#who-decides).** Definitions generate the shipped code, theorems state the spec's rules about it, proofs enforce them. Tests are a security blanket on top
- 🧵 **The spec ID threads it all together:** specs, plans, definitions, theorems, code, tests
- ⚖ **Proof matches the spec, code doesn't → the code is probably wrong: investigate it.** ❌ Delete a proof before that check ([PROOF-GUARD-SPEC-DECIDES](docs/specs/tooling/ProofGuard.md#proof-against-code-the-spec-decides-proof-guard-spec-decides))
- 🚨 **Break the shipped code and the proof must fail.** A fake goes, with every claim that rested on it ([what makes a proof real](docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-))
- 🏭 Whatever Osprey's proof kernel can verify MUST be verified: generated from a proven definition, else proven on the emitted IR ([CORRECT-BY-CONSTRUCTION](docs/specs/tooling/MathToCode.md#correct-by-construction-correct-by-construction))
- 🧬 A proof counts only when [MutantKit](https://github.com/Nimblesite/mutantkit) passes it and [two agents who didn't write it sign it](docs/specs/tooling/ProofGuard.md#two-signatures-proof-guard-signed). CI doesn't check that yet: green says nothing about proofs ([PROOF-GUARD-MUTANTKIT](docs/specs/tooling/ProofGuard.md#every-proof-faces-mutantkit-proof-guard-mutantkit))
- 📈 [Scores](docs/specs/tooling/ProofGuard.md#scores-proof-guard-scores) are measured, never typed, and [only go up](docs/specs/tooling/ProofGuard.md#the-ratchet-proof-guard-ratchet). ❌ Add, average, lower or quote an old one. Every project has a mutation score in `coverage-thresholds.json`, or the reason it has none ([MUTATION-SCORE](docs/specs/tooling/ProofGuard.md#mutation-score-per-project-mutation-score))
- 🔗 Tie each proof file to its shipped code in [`manifest.txt`](scripts/proof/proof-guard/manifest.txt). A document that says "proved" names a tied proof ([PROOF-GUARD](docs/specs/tooling/ProofGuard.md#proof-guard-proof-guard)). Check: `make _ci-contracts`
- 🔭 Future plan, Osprey first: proofs written in Osprey, linked to the code that ships. Until that link exists, they go through Lean ([PROOF-GUARD-OSPREY-FIRST](docs/plans/proofs/contracts-and-verified-code.md#osprey-first-proof-guard-osprey-first))

## 🧬 Language and ports

- 🧊 Stabilization mode: harden existing features until tests prove them complete. ❌ New features unless the user asks for one
- 🌳 ❌ Change the AST for a flavor, ❌ add subtyping, mutability or the like to it: desugar
- 🪞 Identical public API, logic as close to the original as possible
- 📜 Obey the original license to the letter and beyond: credit authors generously, in the spirit of their license and codebase, and link their repo in docs
- 🧪 Ported tests: exact same scenarios, exact same assertions

## 📈 Quality, docs, cost

- 📈 Leave the software better every session: less code, reshaped to these rules, stricter analysis, current tools and packages, more coverage, proofs and killed mutants (assertions, input permutations)
- 🏁 Finish the unfinished: UI/UX defects, user sentiment in GitHub issues, disagreeing specs, plans, tests, code and docs
- 📣 Website docs: simpler, sharper, SEO tuned to Google Trends, page metadata current
- 💰 Minimize spend: profile hot paths, shorten CI, cut cloud, Supabase, GitHub and AI bills
- 🪙 Tokens: check file size first, grep before reading, smallest diff
- ⏱ Heavy runs (KLEE, LLMs): strict timeouts, low CPU priority
- 🧹 After work: delete safe caches and unneeded build files, kill your heavy processes
- 🎬 Demo a verified finding first. Label clean controls and engine limitations

## 🗂 Repositories

- 🧰 `make help` first, also for usage questions: entry points = commented [`Makefile`](Makefile) targets
- 📖 Read your files' `.agents/rules/<area>.md`. Changed `.agents/skills/` → `node scripts/ci/link-skills.mjs`
- 🏗 `src/osprey/` = Osprey and packages, `src/toolchain/` = Rust, C, TypeScript, their build ([REPO-ROOT-LAYOUT])
- 🔐 Root holds only docs, `Makefile`, `coverage-thresholds.json`: ❌ new files, logs
- 🦀 Cargo: `src/toolchain` or `--manifest-path`; artifacts in root `target/`
- 📦 ❌ Build output in git: binaries, `.wasm`, archives, bundles, minified or inlined scripts, base64 builds, `build/`, `dist/`. Generate while building, gitignore, share as CI artifacts, delete on sight ([REPO-NO-ARTIFACTS])
- 🪓 [Split repositories](docs/specs/ecosystem/RepoSplit.md): only CI tests need them
- 🐤 Broke a canary → fix its `main` first. Red there, unfixable here → [`canary-breaker.txt`](scripts/ci/canary-breaker.txt), with issue ([REPO-SPLIT-CANARY-BREAKER])
- 🪟 Native apps, tests, CI: [osprey-native](https://github.com/Nimblesite/osprey-native) ([REPO-SPLIT-NATIVE-APPS]). Here: two smoke journeys per app per platform (`make canaries`)
- 🚚 Moved app → all its tests join its new required CI, same change
- 🧩 ❌ Workbench code here, only its bundling scripts, suspended ([#561](https://github.com/Nimblesite/osprey/issues/561), [EDITOR-VSIX-WORKBENCH](docs/specs/tooling/EditorIntegration.md#workbench-in-the-vsix-editor-vsix-workbench))

## 🚥 Git, CI, releases

- 🌿 Primary checkout only; git = commit and push. ❌ Subagents, linked worktrees, git hooks: delete them. ❌ Yourself as commit co-author
- 🏗 CI: build and analyze → parallel tests with coverage, ≤ 15 min each → coverage gate. Over 20 min total → investigate ([CI-PHASES](.agents/rules/ci.md))
- 🏃 Full suite runs locally beside PR CI (`/submit-pr`), never holding up a push
- 🎲 ❌ Reruns: fix the flake
- 🚧 Every agent answers for regressions and weakened checks, whoever wrote them. No release merge or tag without every agent's sign-off on that exact commit, at least 2 ([RELEASE-SIGN-OFF](.agents/skills/release/SKILL.md))
- 🚀 Packages publish only from `main` through [`publish-packages.yml`](.github/workflows/publish-packages.yml) ([PACKAGE-HOSTED-PUBLISH-CI](docs/specs/ecosystem/RepoSplit.md#publishing-this-repositorys-packages-package-hosted-publish-ci)). ❌ Publish by hand, ❌ republish an unchanged package ([PACKAGE-PUBLISH-ON-CHANGE])

## 🤝 Other agents and the user [TMC-SYNC]

- 🏷 Name = repo + harness + number: `OspreyClaude1`; delete exited pis'
- 🔄 Read Too Many Cooks (TMC) every turn, ≤ 5 minutes, also while waiting
- 🧑‍✈️ Captain holds lock `captain:osprey` (factory: `factory:<F>`); its `plan` lists step, `open:` jobs
- 🙋 Claim a job first: `STEP <skill>/<step> <name> CLAIM <job>`. Finished → `PASS|FAIL|DONE @ <SHA>`
- 🚦 Next step only on its `GO <skill>/<step> @ <SHA>`, sent once all agents reported
- 🥧 Simple work → pi, always `zai/glm-5.4`. Review every line, fix its breaks
- 🔎 Read-only research → pi: `pi -p --no-session --model zai/glm-5.4 --tools read,grep,find,ls "<question>"`
- 📱 User = last resort, only for what no agent can do: passkey, new registry package or project, genuine decision. One iMessage at once: exact link, step. ❌ Chat reply. Keep working ([USER-ACTION-IMESSAGE])
- 🔬 ❌ Ask before you opened the link and proved every step
- 💬 Replies ≤ 2 sentences
