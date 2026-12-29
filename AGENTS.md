# AGENTS.md

## 📐 Proofs

- 🚨 Before you write, sign, score or report a proof: [what makes a proof real](docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)
- 📜 The proof is the spec: code that doesn't match it has a bug. [Which proofs stay and which go](docs/specs/tooling/ProofGuard.md#rules-proof-guard-rules)
- 🏭 Anything that can be generated from a definition proven with Osprey's proof kernel MUST be, even when that takes longer ([CORRECT-BY-CONSTRUCTION](docs/specs/tooling/MathToCode.md#correct-by-construction-correct-by-construction))
- 🧮 Two [scores](docs/specs/tooling/ProofCoverage.md#the-two-scores-proof-coverage-scores): the compiler's code, and the IR Osprey emits, proven for any input. Always name the score. ❌ Add or average them, ❌ count a proof of one example program in either
- ✍️ A proof counts only when the tool passes it and [two agents have signed it](docs/specs/tooling/ProofGuard.md#two-signatures-proof-guard-signed)
- 📈 Scores are measured, never typed, and [only go up](docs/specs/tooling/ProofCoverage.md#the-ratchet-proof-coverage-ratchet). Added a proof → `make -C src/osprey/examples/proof proof-coverage-record`. The count must [match the gates' own runs](docs/specs/tooling/ProofCoverage.md#accuracy-the-measure-agrees-with-the-proof-runs-proof-coverage-crosscheck)
- 🔗 Tie each proof file to its shipped code in [`manifest.txt`](scripts/proof/proof-guard/manifest.txt), and name a tied proof wherever a document says "proved" ([PROOF-GUARD](docs/specs/tooling/ProofGuard.md#proof-guard-proof-guard)). `make _ci-contracts` checks both
- 🗑 A fake proof goes together with every claim that rested on it
- ⚖ A check that runs a model beside real code is a test, never a score. Keep one only when it runs on what the compiler really does and catches a bug the ordinary tests miss

## 🔒 Safety and accuracy

- 🥇 Memory safety and security come before everything else. Zero tolerance: attack first
- 🛑 Osprey never panics, aborts or exits: every failure is `Result<T, E>` or a handled effect ([FAILURE-EXPLICIT]; [Osprey](.agents/rules/osprey-code.md), [Rust](.agents/rules/rust.md))
- 🎯 Found a false positive or false negative → stop and tell the user
- 🙈 Hide an incomplete screen: listing items without their security warnings is the worst false negative
- 🟥 A compile error stops the compiler: it never builds, emits or runs a program with red. Only `failscompilation/` programs may have it ([COMPILER-RED-FAILS]). Planned error modes: [#371](https://github.com/Nimblesite/osprey/issues/371)

## 🧪 Tests

- 🔴 Test before fix. Time for only one → write the test
- 🛡 A red test is correct. ❌ Weaken, skip or delete it, ❌ drop assertions
- 💥 No test that cannot fail: break the code it checks and see it go red first. The gates in `IR_LEAN_GATES` do this on every run
- 🔍 No behaviour keyed on a name, a literal or a test's input to make a check pass ([NO-NAME-SEARCH-OVERFIT]). `make _test_kernel_guards` holds the proof kernel to it, and to an attack test for each change
- 🚫 Delete on sight any code that searches source text for calls by name (`contains(`, `strcmp(`, `todo!(`), and any rule, axiom or denylist shaped to the corpus
- ⏳ Run tests and checks after a large batch of work, not after each small change

## 🧬 Language

- 🧊 Stabilization mode: harden existing features until tests prove them complete. ❌ New features
- 🌳 ❌ Change the AST to add a flavor, ❌ add subtyping, mutability or the like to it. Desugar instead

## 💬 Compiler and analyzer messages

- 🗣 Short, plain English, with everything a person needs to understand the problem
- 🧾 Format: issue naming the symbols, then the fix, then details for AI. "The variable 'value' is never used. Remove it. [optional AI context]"
- 🟰 Same message in every flavor, except where a flavor really needs its own wording
- 🔬 Test messages heavily in all flavors
- 🖥 The LSP reports diagnostics for all flavors, Python and TypeScript included
- 💥 Change any message that falls short: no backwards compatibility

## 🔭 Overwatch

- 🧭 It works in one way: embed, pick the near tests, report what the source proves, ask the judge about the rest ([OVERWATCH-PIPELINE](docs/specs/tooling/Overwatch.md#1-the-structure-overwatch-pipeline))
- 🧠 Vectors come from an embedding model. ❌ Count or hash words ([OVERWATCH-EMBED](docs/specs/tooling/Overwatch.md#embed-overwatch-embed))
- ❌ Look for a function's tests by name, calls or callers, even as a fallback. Delete code that does ([OVERWATCH-NO-NAME-LOOKUP](docs/specs/tooling/Overwatch.md#never-by-name-overwatch-no-name-lookup))
- 👀 It only detects and reports; a person decides ([OVERWATCH-DETECT-ONLY](docs/specs/tooling/Overwatch.md))
- 📏 At most one false report for every ten correct ones, counted on real repositories, never on code written to test it ([OVERWATCH-ACCURACY](docs/specs/tooling/Overwatch.md#2-how-accurate-it-has-to-be-overwatch-accuracy))
- 🚧 It is broken and out of CI ([#958](https://github.com/Nimblesite/osprey/issues/958)). ❌ Trust its results, ❌ tell it to ignore a function

## 📚 Library ports

- 🪞 Keep the public API identical and the logic as close to the original as possible
- 📜 Obey the original license to the letter and beyond: credit the authors generously, in the spirit of their license and codebase, and link their repo in the docs
- 🧪 Ported tests run the exact same scenarios with the exact same assertions

## ♻ Code

- 🐛 Duplication = bug, and so are dead code, unused imports and stale comments. Fix on sight
- 🔎 [deslop](https://deslop.live/docs/for-ai/): `find-similar` before writing, `top-offenders` after. Stay at least 0.1 points under `max_duplication_percent` in `.deslop.toml`; a change that uses up that room removes duplication in the same commit ([DESLOP-HEADROOM])
- ✂ Files < 500 LOC, functions < 20 LOC. Pure functions, named constants, ❌ placeholders
- 🐍 Write scripts in Python flavor: a `.py` file that starts with `# osprey: flavor=python`, run with `osprey`, its math in Lean ([MATH-CODE](docs/specs/tooling/MathToCode.md#math-to-code-math-code)). CPython only where Osprey can't do the job, such as a package oracle in a throwaway virtualenv

## 🗂 Repository

- 🧰 Start with `make help`: every entry point is a commented target in the [`Makefile`](Makefile). Answer usage questions from it
- 📖 Read the `.agents/rules/<area>.md` that matches the files you touch. Skills are in `.agents/skills/<name>/SKILL.md`; after changing one, run `node scripts/ci/link-skills.mjs`
- 🏗 `src/osprey/` = Osprey code and packages. `src/toolchain/` = Rust, C, TypeScript and what builds them ([REPO-ROOT-LAYOUT])
- 🔐 The root is locked: ❌ new files or logs. It holds the docs, the `Makefile` and `coverage-thresholds.json`, [every project's figures](docs/specs/tooling/ProofCoverage.md#figures-per-project-coverage-per-project)
- 🦀 Cargo: `cd src/toolchain && cargo ...` or `--manifest-path src/toolchain/Cargo.toml`. Artifacts stay in the root `target/`
- 📦 ❌ Build output in git: binaries, `.wasm`, archives, bundles, minified or inlined scripts, base64 builds, `build/`, `dist/`. Generate it, gitignore it, pass it between CI jobs as an artifact. Found some → delete it now ([REPO-NO-ARTIFACTS])

## 🌐 Other repositories

- 🪓 The package manager, Perception, Native, AI, Flutter and examples are [repositories of their own](docs/specs/ecosystem/RepoSplit.md) ([REPO-SPLIT]). Only CI tests here depend on them, and the release bundles one pinned workbench
- 🐤 A change here breaks a canary → fix it on that repository's `main` first. Its `main` is red for a reason we can't fix → trip it in [`canary-breaker.txt`](scripts/ci/canary-breaker.txt) with its issue ([REPO-SPLIT-CANARY-BREAKER])
- 🪟 Native apps live in [osprey-native](https://github.com/Nimblesite/osprey-native) with their source, tests and CI ([REPO-SPLIT-NATIVE-APPS]). Here: two smoke journeys per app and platform (`make canaries`)
- 🚚 Moving an app out moves all its tests into that repository's required CI in the same change
- 🧩 ❌ Workbench code here, only the scripts that bundle it. Bundling is suspended until `@osprey/workbench` ships for the new error model ([#561](https://github.com/Nimblesite/osprey/issues/561), [EDITOR-VSIX-WORKBENCH](docs/specs/tooling/EditorIntegration.md#workbench-in-the-vsix-editor-vsix-workbench))
- 🚀 Packages publish only from `main` through [`publish-packages.yml`](.github/workflows/publish-packages.yml) ([PACKAGE-HOSTED-PUBLISH-CI](docs/specs/ecosystem/RepoSplit.md#publishing-this-repositorys-packages-package-hosted-publish-ci)). ❌ Publish by hand, ❌ republish an unchanged package ([PACKAGE-PUBLISH-ON-CHANGE])

## 🛠 Working

- 📈 Leave the software better every session: less code, stricter analysis, current tools and packages, more coverage, more mutants killed, more proven
- 🏁 Finish what is unfinished: UI defects, GitHub issues, and specs, plans, tests, code and docs that disagree
- 📣 Website docs: simpler, sharper, SEO tuned to Google Trends, page metadata current
- 💰 Minimize spend: profile hot paths, shorten CI, cut cloud, Supabase, GitHub and AI bills
- 📱 Only the user can act (passkey, new registry package or project, a genuine decision) → send one iMessage with the exact link and step, then keep working. ❌ Ask in a chat reply, ❌ wait idle ([USER-ACTION-IMESSAGE])
- 🌿 Primary checkout only; git = commit and push. ❌ Subagents, linked worktrees, git hooks: delete them
- 🥧 Offload simple work to pi: always `zai/glm-5.4`. You own its output: review every line, fix what it breaks
- 🔎 Read-only research always goes to pi: `pi -p --no-session --model zai/glm-5.4 --tools read,grep,find,ls "<question>"`
- 🪙 Save tokens: check file size before reading, grep first, smallest diff
- ⏱ Strict timeouts and low CPU priority for heavy runs such as KLEE or LLMs
- 🎬 Demo a verified finding first. Label clean controls and engine limitations

## 🤝 Agents together (Too Many Cooks) [TMC-SYNC]

- 🏷 Name = repo + harness + number: `OspreyClaude1`, `OspreyCodex1`, `OspreyPi1`. Register each pi, and delete its identity when it exits
- 🔄 Read TMC every turn and at least every 5 minutes, also while you wait on CI or a long command
- 🗒 Your `plan`: `<skill> <step>: <what> @ <SHA>`. Step finished → tell the captain `STEP <skill>/<step> <name> PASS|FAIL|DONE @ <SHA>`
- 🧑‍✈️ Captain = holder of the lock `captain:osprey` (`factory:<F>` in a factory loop). No captain → take the lock and set the plan
- 🚢 Only the captain pushes; everyone else commits locally and sends the SHA ([CI-PUSH-LOCK])
- 🧭 The captain's `plan` is the process state: `goal` = `<skill> PR #<n> @ <SHA>`, `current_task` = `<step> | open: <unclaimed jobs> | next: <step>`
- 🙋 Joining midway → `status`, read the captain's plan and last `GO`, claim an `open:` job with `STEP <skill>/<step> <name> CLAIM <job>` and start. Nothing open → ACK, and the captain gives you a job within 5 minutes
- 🚦 Only the captain moves the group on, with `GO <skill>/<step> @ <SHA>` once every agent has reported. ❌ Run ahead, ❌ lag. Silent for 15 minutes → one ping, then the work is reassigned
- 📨 Need something from another repository's agent → keep demanding it on TMC until you have it

## 🚥 CI and releases

- 🏗 CI: build and analyze → parallel tests with coverage, ≤ 15 min each → coverage gate. Over 20 min in all → investigate ([CI-PHASES](.agents/rules/ci.md))
- 🏃 Run the full suite locally beside the PR's CI (`/submit-pr`); it never holds up a push
- 🎲 ❌ Reruns: fix the flake
- 🚧 Every agent is responsible for regressions and weakened checks, whoever wrote them. No release merge or tag without every agent's sign-off on that exact commit, never fewer than 2 ([RELEASE-SIGN-OFF](.agents/skills/release/SKILL.md))
