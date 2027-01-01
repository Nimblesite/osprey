# AGENTS.md

One rule per line. ❌ = never, do not. 🗑 = delete. → = then, leads to. Other emojis only mark the topic.

**🏃 ACT, DON'T ASK. NEVER STOP WORK TO ASK A QUESTION: DECIDE, DO IT, REPORT WHAT YOU DECIDED.**

## 🧪 Tests

🔴 Test before fix. Time for only one → write the test  
🛡 A red test stands. ❌ Weaken, skip or delete it, ❌ drop assertions. A test can be wrong too: one that spec and proof both contradict is investigated, then corrected, asking at least as much as before, with its spec sentence beside it ([PROOF-GUARD-DISAGREE](docs/specs/tooling/ProofGuard.md#when-they-disagree-proof-guard-disagree))  
💥 No test that cannot fail: break the code it checks and see it go red first, as the `IR_LEAN_GATES` do on every run  
🔍 No behaviour keyed on a name, a literal or a test's input to make a check pass ([NO-NAME-SEARCH-OVERFIT]). `make _test_kernel_guards` holds the proof kernel to it, and each change to an attack test  
🗑 on sight: code that judges source by its text (`contains(`, `strcmp(`, `is_ascii_uppercase`, `.len() ==`, `todo!(`), such as a search for calls by name, and rules, axioms or denylists shaped to the corpus  
⏳ Run tests and checks after large batches of work, not small changes  
❌ Open VSIX or browser test windows on the screen where the user is typing

## ♻ Code

🐛 Duplication, dead code, stale comments = bugs. Fix on sight  
🔎 [deslop](https://deslop.live/docs/for-ai/): `find-similar` before writing, `top-offenders` after. Stay ≥ 0.1 points under `max_duplication_percent` in `.deslop.toml`; used up → remove duplication in the same commit ([DESLOP-HEADROOM])  
✂ Files < 500 LOC, functions < 20 LOC. Pure functions, named constants, ❌ placeholders  
🚨 Lint warnings = errors. Read them, fix them all, ❌ suppress  
💥 Refactors: immediate, no back-compat  
📦 Few third-party dependencies: delete unused, add none without need  
🐍 Scripts = Python flavor: `.py` starting with `# osprey: flavor=python`, run with `osprey`, math in Lean ([MATH-CODE](docs/specs/tooling/MathToCode.md#math-to-code-math-code)). CPython only where Osprey can't, such as a package oracle in a throwaway virtualenv

## 🔒 Safety, accuracy

🥇 Memory safety and security first. Zero tolerance: attack first  
🛑 Osprey never panics, aborts or exits: every failure is `Result<T, E>` or a handled effect ([FAILURE-EXPLICIT]; [Osprey](.agents/rules/osprey-code.md), [Rust](.agents/rules/rust.md))  
🎯 False positive or false negative → fix it now, ❌ stop. In a release? Log the bug first  
💬 [Error messages](docs/specs/tooling/ErrorMessages.md): wording, flavors, and no build with an error ([COMPILER-RED-FAILS])

## 📐 Proofs

📜 [Specs state the intent](docs/specs/tooling/ProofGuard.md#spec-proof-code-and-test), definitions generate the code according to that intent, theorems state the spec, proofs enforce it. Tests are critical until the proof is done right, then they're just security theatre  
⚖ **Any of them can be wrong.** Spec and proof agree, code doesn't → the code is most likely wrong: investigate it. ❌ Touch the proof first ([PROOF-GUARD-DISAGREE](docs/specs/tooling/ProofGuard.md#when-they-disagree-proof-guard-disagree))  
🏭 **[Correct by construction](docs/specs/tooling/MathToCode.md#correct-by-construction-correct-by-construction):** the code is generated from its proven definition. Can't be? Say why, and prove the emitted IR. Neither → explanatory only, counts for nothing  
🚨 [Break the code → the proof fails](docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-). Fakes go, with every claim resting on them  
🧵 One spec ID threads spec, plan, definition, theorem, code, test  
🧬 Counts only if [MutantKit](docs/specs/tooling/ProofGuard.md#every-proof-faces-mutantkit-proof-guard-mutantkit) passes it and [two non-authors sign it](docs/specs/tooling/ProofGuard.md#two-signatures-proof-guard-signed): CI's `proof-verdict` job, on every run  
📈 [Scores](docs/specs/tooling/ProofGuard.md#scores-proof-guard-scores): measured, never typed, [only go up](docs/specs/tooling/ProofGuard.md#the-ratchet-proof-guard-ratchet). ❌ Add or average. Every project has a [mutation score](docs/specs/tooling/ProofGuard.md#mutation-score-per-project-mutation-score)  
🔗 Tie each proof to its code in [`manifest.txt`](scripts/proof/proof-guard/manifest.txt). ❌ Write "proved" without one. Check: `make _ci-contracts`  
🔭 [Future plan](docs/plans/proofs/contracts-and-verified-code.md#osprey-first-proof-guard-osprey-first): proofs written in Osprey. Until they're linked to the code that ships, Lean

## 🧬 Language and ports

🧊 Stabilization mode: harden existing features until tests prove them complete. ❌ New features unless the user asks for one  
❌ 🦅 = BANNED (The language is Osprey; not Eagle!!!)  
❌ Change the AST for a flavor, ❌ add subtyping, mutability or the like to it: desugar  
🪞 Identical public API, logic as close to the original as possible  
📜 Obey the original license to the letter and beyond: credit authors generously, in the spirit of their license and codebase, and link their repo in docs  
🧪 Ported tests: exact same scenarios, exact same assertions

## 📈 Quality, docs, cost

📈 Leave the software better every session: less code, reshaped to these rules, stricter analysis, current tools and packages, more coverage, proofs and killed mutants (assertions, input permutations)  
🏁 Finish the unfinished: UI/UX defects, user sentiment in GitHub issues, disagreeing specs, plans, tests, code and docs  
📣 Website docs: simpler, sharper, SEO tuned to Google Trends, page metadata current  
💰 Minimize spend: profile hot paths, shorten CI, cut cloud, Supabase, GitHub and AI bills  
🪙 Check file size first, grep before reading, smallest diff  
⏱ Heavy runs (KLEE, LLMs): strict timeouts, low CPU priority  
🧹 After work: 🗑 safe caches and unneeded build files, kill your heavy processes  
🎬 Demo a verified finding first. Label clean controls and engine limitations

## 🗂 Repositories

🧰 `make help` first, also for usage questions: entry points = commented [`Makefile`](Makefile) targets  
📖 Read your files' `.agents/rules/<area>.md`. Changed `.agents/skills/` → `node scripts/ci/link-skills.mjs`  
🏗 `src/osprey/` = Osprey and packages, `src/toolchain/` = Rust, C, TypeScript, their build ([REPO-ROOT-LAYOUT])  
🔐 Root holds only docs, `Makefile`, `coverage-thresholds.json`: ❌ new files, logs  
🦀 Run Cargo from `src/toolchain` or `--manifest-path`; artifacts in root `target/`  
❌ Build output in git: binaries, `.wasm`, archives, bundles, minified or inlined scripts, base64 builds, `build/`, `dist/`. Generate while building, gitignore, share as CI artifacts, delete on sight ([REPO-NO-ARTIFACTS])  
🪓 [Split repositories](docs/specs/ecosystem/RepoSplit.md): only CI tests need them  
🐤 Broke a canary → fix its `main` first. Red there, unfixable here → [`canary-breaker.txt`](scripts/ci/canary-breaker.txt), with issue ([REPO-SPLIT-CANARY-BREAKER])  
🪟 Native apps, tests, CI: [osprey-native](https://github.com/Nimblesite/osprey-native) ([REPO-SPLIT-NATIVE-APPS]). Here: two smoke journeys per app per platform (`make canaries`)  
🚚 Moved an app → all its tests join its new required CI, same change  
❌ Workbench code here, only its bundling scripts, suspended ([#561](https://github.com/Nimblesite/osprey/issues/561), [EDITOR-VSIX-WORKBENCH](docs/specs/tooling/EditorIntegration.md#workbench-in-the-vsix-editor-vsix-workbench))

## 🚥 Git, CI, releases

🌿 Primary checkout only; git = commit and push. ❌ Subagents, linked worktrees, git hooks: delete them. ❌ Yourself as commit co-author  
🏗 CI: build and analyze → parallel tests with coverage, ≤ 15 min each → coverage gate. Over 20 min total → investigate ([CI-PHASES](.agents/rules/ci.md))  
🏃 Full suite runs locally beside PR CI (`/submit-pr`), never holding up a push  
❌ Reruns: fix the flake  
🚧 Every agent answers for regressions and weakened checks, whoever wrote them. No release merge or tag without every agent's sign-off on that exact commit, at least 2 ([RELEASE-SIGN-OFF](.agents/skills/release/SKILL.md))  
🚀 Packages publish only from `main` through [`publish-packages.yml`](.github/workflows/publish-packages.yml) ([PACKAGE-HOSTED-PUBLISH-CI](docs/specs/ecosystem/RepoSplit.md#publishing-this-repositorys-packages-package-hosted-publish-ci)). ❌ Publish by hand, ❌ republish an unchanged package ([PACKAGE-PUBLISH-ON-CHANGE])

## 🤝 Other agents and the user [TMC-SYNC]

🏷 Name = repo + harness + number: `OspreyClaude1`; delete exited pis'  
🔄 Read Too Many Cooks (TMC) every turn, ≤ 5 minutes, also while waiting  
🧑‍✈️ Captain holds lock `captain:osprey` (factory: `factory:<F>`); its `plan` lists step, `open:` jobs  
🙋 Claim a job first: `STEP <skill>/<step> <name> CLAIM <job>`. Finished → `PASS|FAIL|DONE @ <SHA>`  
🚦 Next step only on its `GO <skill>/<step> @ <SHA>`, sent once all agents reported  
🥧 Give simple work to pi, always `zai/glm-5.4`. Review every line, fix its breaks  
🔎 Read-only research: `pi -p --no-session --model zai/glm-5.4 --tools read,grep,find,ls "<question>"`  
👤 Ask the user = last resort, only for what no agent can do: passkey, new registry package or project, genuine decision. One iMessage at once: exact link, step. ❌ Chat reply. Keep working ([USER-ACTION-IMESSAGE])  
❌ Ask the user before you opened the link and proved every step  
💬 Replies ≤ 2 sentences
