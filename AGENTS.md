# AGENTS.md

**🏃 ACT, DON'T ASK. NEVER STOP WORK TO ASK A QUESTION: DECIDE, DO IT, REPORT WHAT YOU DECIDED.**

## 🧪 Tests

- 🔴 Test before fix. Time for only one → write the test
- 🛡 A red test is correct. ❌ Weaken, skip or delete it, ❌ drop assertions
- 💥 No test that cannot fail: break the code it checks and see it go red first, as the `IR_LEAN_GATES` do on every run
- 🔍 No behaviour keyed on a name, a literal or a test's input to make a check pass ([NO-NAME-SEARCH-OVERFIT]). `make _test_kernel_guards` holds the proof kernel to it, and each change to an attack test
- 🚫 Delete on sight: code that searches source text for calls by name (`contains(`, `strcmp(`, `todo!(`), and rules, axioms or denylists shaped to the corpus
- ⏳ Run tests and checks after large batches of work, not small changes
- 🖥 ❌ Open VSIX or browser test windows on the screen where the user is typing

## ♻ Code

- 🐛 Duplication, dead code, unused imports and stale comments = bugs. Fix on sight
- 🔎 [deslop](https://deslop.live/docs/for-ai/): `find-similar` before writing, `top-offenders` after. Stay 0.1 points under `max_duplication_percent` in `.deslop.toml`; used up → remove duplication in the same commit ([DESLOP-HEADROOM])
- ✂ Files < 500 LOC, functions < 20 LOC. Pure functions, named constants, ❌ placeholders
- 🚨 Important lints = errors
- 💥 Refactors: violent, immediate, no back-compat
- 📦 Few third-party dependencies: delete unused, add none without need
- 🐍 Scripts = Python flavor: `.py` starting with `# osprey: flavor=python`, run with `osprey`, math in Lean ([MATH-CODE](docs/specs/tooling/MathToCode.md#math-to-code-math-code)). CPython only where Osprey can't, such as a package oracle in a throwaway virtualenv

## 🔒 Safety, accuracy

- 🥇 Memory safety and security first. Zero tolerance: attack first
- 🛑 Osprey never panics, aborts or exits: every failure is `Result<T, E>` or a handled effect ([FAILURE-EXPLICIT]; [Osprey](.agents/rules/osprey-code.md), [Rust](.agents/rules/rust.md))
- 🎯 False positive or false negative → fix it now, ❌ stop. In a release? Log the bug first
- 💬 [Error messages](docs/specs/tooling/ErrorMessages.md): wording, flavors, and no build with an error ([COMPILER-RED-FAILS])

## 📐 Proofs

- 🚨 Before writing, signing, scoring or reporting one: [what makes a proof real](docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)
- 📜 The proof is the spec: code that doesn't match it has a bug. [Which proofs stay and which go](docs/specs/tooling/ProofGuard.md#rules-proof-guard-rules)
- 🏭 Whatever can be generated from a definition proven with Osprey's proof kernel MUST be, even if it takes longer ([CORRECT-BY-CONSTRUCTION](docs/specs/tooling/MathToCode.md#correct-by-construction-correct-by-construction))
- 🧮 Always name the [score](docs/specs/tooling/ProofCoverage.md#the-two-scores-proof-coverage-scores). ❌ Add or average scores, ❌ count one example program's proof in any
- ✍️ A proof counts only when the tool passes it and [two agents have signed it](docs/specs/tooling/ProofGuard.md#two-signatures-proof-guard-signed)
- 📈 Scores are measured, never typed, and [only go up](docs/specs/tooling/ProofCoverage.md#the-ratchet-proof-coverage-ratchet). Added a proof → `make -C src/osprey/examples/proof proof-coverage-record`. Counts must [match the gates' runs](docs/specs/tooling/ProofCoverage.md#accuracy-the-measure-agrees-with-the-proof-runs-proof-coverage-crosscheck)
- 🔗 Tie each proof file to its shipped code in [`manifest.txt`](scripts/proof/proof-guard/manifest.txt). A document that says "proved" names a tied proof ([PROOF-GUARD](docs/specs/tooling/ProofGuard.md#proof-guard-proof-guard)). Check: `make _ci-contracts`
- 🗑 A fake proof goes, with every claim that rested on it
- ⚖ A check that runs a model beside real code is a test, never a score. Keep it only if it runs on what the compiler really does and catches a bug ordinary tests miss

## 🧬 Language and ports

- 🧊 Stabilization mode: harden existing features until tests prove them complete. ❌ New features unless the user asks for one
- 🌳 ❌ Change the AST for a flavor (subtyping, mutability…): desugar
- 🪞 Identical public API, logic as close to the original as possible
- 📜 Obey the original license to the letter and beyond: credit authors generously, in the spirit of their license and codebase, and link their repo in docs
- 🧪 Ported tests: exact same scenarios, exact same assertions

## 📈 Quality, docs, cost

- 📈 Leave the software better every session: less code, stricter analysis, current tools and packages, more coverage, mutants killed and proofs
- 🏁 Finish the unfinished: UI defects, GitHub issues, disagreeing specs, plans, tests, code and docs
- 📣 Website docs: simpler, sharper, SEO tuned to Google Trends, page metadata current
- 💰 Minimize spend: profile hot paths, shorten CI, cut cloud, Supabase, GitHub and AI bills
- 🪙 Tokens: check file size first, grep before reading, smallest diff
- ⏱ Heavy runs (KLEE, LLMs): strict timeouts, low CPU priority
- 🧹 After work: delete safe caches and unneeded build files, kill your heavy processes
- 🎬 Demo a verified finding first. Label clean controls and engine limitations

## 🗂 Repositories

- 🧰 `make help` first, also for usage questions: every entry point is a commented target in the [`Makefile`](Makefile)
- 📖 Read the `.agents/rules/<area>.md` for the files you touch. Skills: `.agents/skills/<name>/SKILL.md`; after a change, `node scripts/ci/link-skills.mjs`
- 🏗 `src/osprey/` = Osprey code and packages. `src/toolchain/` = Rust, C, TypeScript and what builds them ([REPO-ROOT-LAYOUT])
- 🔐 Locked root: ❌ new files or logs. It holds the docs, `Makefile` and `coverage-thresholds.json`
- 🦀 Cargo: `cd src/toolchain && cargo ...` or `--manifest-path src/toolchain/Cargo.toml`. Artifacts stay in the root `target/`
- 📦 ❌ Build output in git: binaries, `.wasm`, archives, bundles, minified or inlined scripts, base64 builds, `build/`, `dist/`. Generate, gitignore, pass between CI jobs as artifacts. Found some → delete now ([REPO-NO-ARTIFACTS])
- 🪓 [Own repositories](docs/specs/ecosystem/RepoSplit.md): package manager, Perception, Native, AI, Flutter, examples ([REPO-SPLIT]). Only CI tests depend on them; the release bundles one pinned workbench
- 🐤 Change breaks a canary → fix that repository's `main` first. Red there for a reason we can't fix → trip it in [`canary-breaker.txt`](scripts/ci/canary-breaker.txt) with its issue ([REPO-SPLIT-CANARY-BREAKER])
- 🪟 Native apps, their tests and CI live in [osprey-native](https://github.com/Nimblesite/osprey-native) ([REPO-SPLIT-NATIVE-APPS]). Here: two smoke journeys per app and platform (`make canaries`)
- 🚚 Moving an app out moves all its tests into that repository's required CI, same change
- 🧩 ❌ Workbench code here, only its bundling scripts. Suspended until `@osprey/workbench` ships for the new error model ([#561](https://github.com/Nimblesite/osprey/issues/561), [EDITOR-VSIX-WORKBENCH](docs/specs/tooling/EditorIntegration.md#workbench-in-the-vsix-editor-vsix-workbench))

## 🚥 Git, CI, releases

- 🌿 Primary checkout only; git = commit and push. ❌ Subagents, linked worktrees, git hooks: delete them. ❌ Yourself as commit co-author
- 🏗 CI: build and analyze → parallel tests with coverage, ≤ 15 min each → coverage gate. Over 20 min total → investigate ([CI-PHASES](.agents/rules/ci.md))
- 🏃 Full suite runs locally beside PR CI (`/submit-pr`), never holding up a push
- 🎲 ❌ Reruns: fix the flake
- 🚧 Every agent answers for regressions and weakened checks, whoever wrote them. No release merge or tag without every agent's sign-off on that exact commit, at least 2 ([RELEASE-SIGN-OFF](.agents/skills/release/SKILL.md))
- 🚀 Packages publish only from `main` through [`publish-packages.yml`](.github/workflows/publish-packages.yml) ([PACKAGE-HOSTED-PUBLISH-CI](docs/specs/ecosystem/RepoSplit.md#publishing-this-repositorys-packages-package-hosted-publish-ci)). ❌ Publish by hand, ❌ republish an unchanged package ([PACKAGE-PUBLISH-ON-CHANGE])

## 🤝 Other agents and the user [TMC-SYNC]

- 🏷 Name = repo + harness + number: `OspreyClaude1`, `OspreyPi1`. Delete a pi's identity when it exits
- 🔄 Read Too Many Cooks (TMC) every turn and at least every 5 minutes
- 🧑‍✈️ Captain = holder of the lock `captain:osprey` (`factory:<F>` in a factory loop). Its `plan` lists the step and the `open:` jobs
- 🙋 Claim an `open:` job before starting: `STEP <skill>/<step> <name> CLAIM <job>`. Finished → `PASS|FAIL|DONE @ <SHA>`
- 🚦 Next step only on the captain's `GO <skill>/<step> @ <SHA>`
- 🥧 Simple work → pi, always `zai/glm-5.4`. You own its output: review every line, fix its breaks
- 🔎 Read-only research → always pi: `pi -p --no-session --model zai/glm-5.4 --tools read,grep,find,ls "<question>"`
- 📱 Contact the user as a last resort, only for what no agent can do: passkey, new registry package or project, genuine decision. One iMessage with the exact link and step, then keep working. ❌ Ask in a chat reply, ❌ wait idle ([USER-ACTION-IMESSAGE])
- 🔬 First prove the user can do it: open that link, check every step works now. ❌ Ask for anything untested or broken
- 💬 Replies ≤ 2 sentences
