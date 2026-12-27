# ⛔ WARNING: PROVE REAL BEHAVIOUR OR GET OUT ⛔

**A CLAIM THAT ENFORCES NOTHING IS WORSE THAN NO CLAIM. IT IS A LIE WITH A GREEN TICK.**

**BREAK THE SHIPPED CODE. THE PROOF MUST FAIL. IF IT STILL PASSES, IT IS BULLSHIT: IT SCORES ZERO, CI FAILS, AND IT DOES NOT GO IN THE REPO AS A PROOF.**

This holds for every type 1 and type 2 theorem, one by one. A theorem is out if it:

- is about code that doesn't ship
- restates its own definition
- rests on an assumption that the real code doesn't check
- covers chosen inputs but claims all of them
- enforces nothing useful

**THE SCORE IS NOT THE GOAL. ENFORCED BEHAVIOUR IS. RAISE THE SCORE WITHOUT ENFORCING BEHAVIOUR AND YOU ARE FAKING IT. YOU WILL BE CAUGHT, NAMED AND REVERTED.**

**FIX THE PROOF OR BASH IT DOWN TO EXPLANATORY (type 3).** Never weaken a claim to keep its score. It stays type 3 until the fixed proof passes the checks.

# AGENTS.md

⚠️ **A PROOF IS ABOUT THE CODE THAT SHIPS, OR IT PROVES NOTHING. EVERY PROOF IS MARKED MECHANICALLY AS ONE OF THESE ([CORRECT-BY-CONSTRUCTION](docs/specs/tooling/MathToCode.md#correct-by-construction-correct-by-construction)):**
1. **CORRECT BY CONSTRUCTION:** the code that ships, compiler code or emitted IR, is GENERATED from the proven definition. ALWAYS PREFERRED: replace hand-written code with generated code, even when that takes longer
2. **PROOF OF EMITTED IR (IR TO LEAN):** the theorem is about the IR that the compiler really emits, translated from it on every run. It proves that IR and NOTHING ELSE: not the compiler, not other programs
3. **EXPLANATORY:** a model. It tells the story of the ideal design and says NOTHING about whether the real code is correct. Turn it into kind 1 or 2 wherever that is possible and keep few. Each one carries the mechanical marker, opens with `⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️`, says WHY kind 1 or 2 is not possible yet, and stays OUT OF CI
- 🔎 **THE MARKER IS NEVER TRUSTED ([PROOF-GUARD-KIND](docs/specs/tooling/ProofGuard.md#what-a-proof-is-really-about-proof-guard-kind)).** A TOOL works out what each proof really depends on. Tied to no generated code and no emitted IR → it is EXPLANATORY, whatever its marker says. CI FAILS when marker and tool disagree. Explanatory proofs may stay as DESIGN GOALS, never as evidence
- 🚨 **INVIOLABLE: THE FORMAL VERIFICATION SCORES COUNT ONLY KINDS 1 AND 2, BY THE TOOL'S ANSWER AND NEVER BY THE MARKER.** ❌ A MODEL, AN EXPLANATORY PROOF, A TEST OR ANY OTHER CHECK IN ANY SCORE, EVER, even if the honest score is 0%
- 🧮 **TWO SCORES, NEVER ADDED OR AVERAGED, NEVER ONE WITHOUT ITS NAME:** the COMPILER's own code, and the IR that Osprey emits (its runtime and each language feature, proven for ANY input). A proof of one example program's IR is a separate count that raises neither
- ❌ Never pass an explanatory proof off as saying anything about the compiler or its code, and never pass a proof of some IR off as a proof of the compiler, in code, docs, website, PRs or replies
- **A check that runs a model beside real code is a TEST, and VERY SPARING.** Keep one only when it runs on what the compiler really does AND catches a real bug that the ordinary tests miss. Call it a test, never score it ⚠️

⚠️ MODIFYING THE AST FOR THE SAKE OF ADDING A FLAVOR IS ILLEGAL. DO NOT ADD SUBTYPING OR MUTABILITY ETC. TO THE AST. USE DESUGARING ETC ⚠️

⚠️ ANYTHING THAT CAN BE GENERATED FROM A DEFINITION PROVEN WITH OSPREY'S PROOF KERNEL ***MUST*** BE GENERATED FROM ONE. WHERE THAT IS NOT POSSIBLE YET, PROVE THE IR THAT THE COMPILER EMITS. THIS IS AN ABSOLUTE, MANDATORY INVARIANT ⚠️

⚠️ ANY CODE THAT SEARCHES SOURCE TEXT FOR FUNCTION CALLS BY NAME (e.g. `contains(`, `strcmp(`, `is_ascii_uppercase`, `.len() ==`, `todo!(`, or corpus-shaped custom rules/axioms/denylists) IS LITERALLY OVERFITTING AND IS STRICTLY BANNED ([NO-NAME-SEARCH-OVERFIT]). DELETE IT ON SIGHT ⚠️

⚠️ OVERWATCH WORKS IN ONE WAY ([OVERWATCH-PIPELINE](docs/specs/tooling/Overwatch.md)): 1. EMBED EVERY FUNCTION AND EVERY TEST. 2. PICK THE TESTS THAT ARE NEAR ENOUGH TO EACH FUNCTION: A CALIBRATED THRESHOLD DECIDES, THE MAXIMUM IS ONLY A CAP. 3. REPORT THE OVERFITS THAT THE SOURCE PROVES. 4. ASK THE JUDGE ABOUT ALL OTHER FUNCTIONS.
- **VECTOR SEARCH IS ABOUT SEMANTICS, NOT SPELLING** ([OVERWATCH-EMBED]): VECTORS COME FROM AN EMBEDDING MODEL. COUNTING OR HASHING WORDS IS ILLEGAL
- **LOOKING FOR THE TESTS OF A FUNCTION BY ITS NAME IS ILLEGAL** ([OVERWATCH-NO-NAME-LOOKUP]): NO SEARCH FOR CALLS, NO CHAINS OF CALLERS, NO FALLBACK. DELETE IT WITH EXTREME PREJUDICE
- **OVERWATCH ONLY DETECTS AND REPORTS** ([OVERWATCH-DETECT-ONLY]): IT NEVER CHANGES, DELETES OR FIXES THE CODE IT CHECKS. A PERSON REVIEWS THE REPORT AND DECIDES
- **ONE FALSE REPORT IS ALLOWED FOR EVERY TEN CORRECT ONES** ([OVERWATCH-ACCURACY]), COUNTED ON REAL, ORDINARY REPOSITORIES. CODE WRITTEN TO TEST OVERWATCH COUNTS FOR NOTHING THERE ⚠️

⚠️ LIBRARY PORTS
- WHEN PORTING LIBRARIES FROM OTHER LANGUAGES, KEEP THE PUBLIC API IDENTICAL, AND THE LOGIC AS CLOSE TO THE ORIGINAL AS POSSIBLE
- YOU MUST OBEY THE ORIGINAL LICENSE TO THE LETTER AND BEYOND. DO NOT VIOLATE ANY LICENSE IN ANY WAY. GO OUT OF YOUR WAY TO PAY ATTRIBUTION ACCORDING TO THE SPIRIT OF THE LICENSE AND THE SENTIMENT FOUND IN THE ORIGINAL CODEBASE. LINK BACK TO THE REPO/CODEBASE IN DOCS
- WHEN PORTING TESTS FOR THESE LIBRARIES FROM OTHER LANGUAGES, THE TESTS MUST RUN THROUGH THE EXACT SAME SCENARIOS AND APPLY THE EXACT SAME ASSERTIONS. THE TESTS ARE THE BEDROCK OF THE PROCESS ⚠️

**Stabilization mode:** harden existing features until tests prove them complete. ❌ new features.

## Memory safety and security
- 1️⃣ PRIORITY
- 0️⃣ tolerance for memory safety issues. Attack first
- Fix safety/security issues above all else

## 📈 Quality mandate
- 🎯 **Every session leaves the software better than it found it.** Leaner code: dead and duplicated code gone, static analysis one notch stricter, code reshaped to match this file's rules, tools and packages current. Faster and cheaper: profiled hot paths, shorter CI runs, smaller cloud, Supabase, GitHub and AI bills
- 🧪 **Prove it, finish it, ship it clearly.** More coverage, a higher mutation score from extra assertions and input permutations, formal verification ratcheted up wherever it reaches; unfinished work completed; UI/UX defects fixed; specs, plans, tests, code and docs agreeing with each other; user sentiment in GitHub issues answered; website docs simpler and clearer with sharper messaging, SEO tuned to Google Trends and page metadata kept current

## Workflow
- 🏷️ **TMC names = repo + harness + number** (`OspreyClaude1`, `OspreyCodex1`, `OspreyPi1`): anyone reading TMC must see which repo and which harness an agent is. Register under that name; ❌ names without both
- ❌ subagents, linked worktrees, git hooks (delete them). Primary checkout only; git = commit/push
- 📱 **Only the user can act → iMessage them, then keep working ([USER-ACTION-IMESSAGE]).** Passkey approvals, creating a registry package or project, a genuine decision: send one iMessage with the exact link and step, the moment it is needed. ❌ "you do X" in a chat reply; ❌ waiting idle. Everything that does not need the user carries on. Another repository's agent is not the user: demand what you need from it on TMC until you have it
- Don't run tests/checks after small changes; run them after large batches of work only
- 🐍 **Prefer Python flavor Osprey over CPython.** Write scripts (generators, analysis, one-liners) as a `.py` file starting with `# osprey: flavor=python` and run it with **`osprey`**; its math goes in Lean ([MATH-CODE]). CPython (`python3`) is allowed where Osprey cannot do the job, such as a package oracle that runs the original library in a throwaway virtualenv
- **One pusher ([CI-PUSH-LOCK]).** Only the holder of the TMC lock `captain:osprey` (`factory:<F>` inside a factory loop) pushes; everyone else commits locally and sends it the SHA. The full suite runs locally alongside PR CI (`/submit-pr`) and never holds a push. 🚦 **CI = 3 phases [CI-PHASES]:** build + analyze → every suite in parallel with coverage, ≤ 15 min each → coverage gate; whole run ≤ 20 min or investigate. ❌ reruns: fix flakes
- 🔄 **[TMC-SYNC] Everyone in lockstep on Too Many Cooks:**
  - Read TMC every turn AND at least every 5 minutes while working with other agents (a 5-minute loop, also while waiting on CI or a long command)
  - Your `plan` always says `<skill> <step>: <what> @ <SHA>`; on finishing a step, send the captain `STEP <skill>/<step> <name> PASS|FAIL|DONE @ <SHA>`
  - The captain's `plan` is the process state: `goal` = `<skill> PR #<n> @ <SHA>`, `current_task` = `<step> | open: <unclaimed jobs> | next: <step>`
  - **Joining mid-process:** `status` → the captain holds `captain:osprey` (`factory:<F>` in a factory); read its plan and last `GO`, claim one `open:` job with `STEP <skill>/<step> <name> CLAIM <job>` and start at once. Nothing open → ACK; the captain hands you a job within 5 minutes. No captain → acquire the lock and set the plan state
  - Only the captain moves the group on: `GO <skill>/<step> @ <SHA>` once every agent has reported. ❌ running ahead, ❌ lagging; silent 15 minutes → one ping, then its work is reassigned
- 🔎 **Read-only research ALWAYS goes to pi agents (user order):** `pi -p --no-session --model zai/glm-5.4 --tools read,grep,find,ls "<question>"`
- 🚧 **All agents are the gate ([RELEASE-SIGN-OFF]).** Every agent is officially RESPONSIBLE for regressions and for any weakening of verification, whoever wrote them. Nothing merges for a release or gets tagged without every agent's sign-off on that exact commit, never fewer than 2 ([release skill](.agents/skills/release/SKILL.md))
- **Offload legwork (repetitive, simple work) to pi agents:** ALWAYS `zai/glm-5.4`; ❌ every other model; register each pi on TMC, delete its identity when it exits. You launched it, you own its output: review every line and fix whatever it breaks
- **Tokens:** check file size before reading, grep first, smallest diff
- **Put strict timeouts on heavy CPU runs like KLEE or LLMs** run with lower CPU priority if possible
- **Entry points = commented make targets.** Answer usage questions from `make help`. Demo findings with a verified finding first; label clean controls and engine limitations
- 🚫📦 **Compiled artifacts in git are BANNED ([REPO-NO-ARTIFACTS]).** Never commit build output: binaries, `.wasm`, archives, bundles, minified or inlined scripts, base64-embedded builds, `build/`/`dist/` folders. Generate it at build time, gitignore it, ship it between CI jobs as an artifact. Found one → delete it now
- **Root is locked ([REPO-ROOT-LAYOUT]):** `src/osprey/` = Osprey code and its packages (the FerroUI host is the `ferroui` package); `src/toolchain/` = Rust, C, TypeScript and everything that builds it. The root holds only `coverage-thresholds.json` (each project's test coverage threshold and formal verification figures, [COVERAGE-PER-PROJECT]) beside the docs and `Makefile`; no logs or new files there. Root Cargo workspace = `src/toolchain/Cargo.toml`: run `cd src/toolchain && cargo ...` or pass `--manifest-path`; artifacts stay in root `target/`

## Correctness
- 🟥 **RED = FAIL ([COMPILER-RED-FAILS]).** A compile error stops the compiler: it never builds, emits or runs a program with red (today it prints every error, then stops). Planned, not built ([#371](https://github.com/Nimblesite/osprey/issues/371)): **fastfail** default (stop at the first error), **all messages** opt-in, **yolo** (build despite red) explicit opt-in only, never CI. `failscompilation/` programs are the only red allowed.
- **Accuracy above all.** False positive/negative = 🛑 stop and tell user. Listing items without their security warnings is the worst false negative → hide incomplete screens.
- **Test before fix.** If only one, write the test. A red test is correct: ❌ weaken, skip, delete or drop assertions.
- 🔒 **The formal verification scores count ONLY code generated from a proven definition and emitted IR that a kernel-checked theorem is about ([PROOF-COVERAGE], [PROOF-COVERAGE-IR]).** A proof of IR counts for the functions it covers and nothing more, and the published figure says which code it measured. Models and tests add nothing. Each project's figure lives in its node of `coverage-thresholds.json` (`formal_verification.code`/`ir`/`ir_proved`, or `formal_verification_exempt` with the reason), is measured and never typed by hand, and ONLY RATCHETS UP ([PROOF-COVERAGE-RATCHET]): CI fails any PR that lowers a figure of 30% or more or loses a proof listed in an `ir_proved`. A PR that adds a proof records it (`make -C src/osprey/examples/proof proof-coverage-record`). The count must match each proof gate's own run exactly ([PROOF-COVERAGE-CROSSCHECK])
- 🚫 **No fake proofs ([PROOF-GUARD]).** A theorem about a hand-written stand-in says nothing about Osprey: ❌ let one claim to cover real code, in a proof, spec, comment or PR. `scripts/proof/proof-guard/manifest.txt` ties each proof file to the shipped code it is about, and `make _ci-contracts` fails on a proof with no tie and on a document that says "proved" without naming a tied proof
- 🧪 **No test that cannot fail.** See it red first: break the code it checks. The gates in `IR_LEAN_GATES` do so on every run: each refuses broken copies of the code its theorems are about
- 🔍 **No behaviour keyed on a name, a literal or a test's input to make a check pass** ([NO-NAME-SEARCH-OVERFIT]). `make _test_kernel_guards` fails when the proof kernel goes by a name or changes without an attack test; [Overwatch](docs/specs/tooling/Overwatch.md) fails CI on code that memorized its tests ([OVERWATCH-CI-GATE])
- 🗑️ **Replace a fake, ❌ excuse it.** "It is only a model" is not a tie. Generate the shipped code from the proven definition, else prove the IR the compiler emits, else mark the file explanatory and keep it out of CI. Delete it only when it explains nothing. Every claim that rested on it goes in the same change
- 🛑 **Osprey never panics, aborts or exits** ([FAILURE-EXPLICIT]): every failure is `Result<T, E>` or a handled effect; details in [osprey-code](.agents/rules/osprey-code.md) and [rust](.agents/rules/rust.md).

## Compiler Diagnostic Output (Emitted by compiler or analyzer)
- Simple, plain English and contain all the relevant information to help the reader understand what the diagnostic means. 
- HUMAN READABLE, with extra details for AI at the end that don't disrupt the readability
- Format: [Describe issue with concrete mentions of symbols]. [Remediation recommendation]. [AI details] <- E.g. "The variable 'value' is never used. Remove it. [optional AI context here]"
- Messages should be MOSTLY UNIFORM across flavors (shared), although some nuance is required where the message may be slightly different across flavors (only extreme cases). 
- Messages must be HEAVILY tested across ALL flavors
- The LSP MUST report diagnostics for ALL flavors, including python, typescript etc - not just the OSprey native flavors
- SHORT
- Don't be afraid to change a message if it doesn't meet the criteria. We owe ZERO backwards compatibility here right now

## Code
- 🐛 **Duplication and superfluous code are bugs** — copies, parallel versions, dead code, unused imports, stale comments. Fix on sight. Run [deslop](https://deslop.live/docs/for-ai/) routinely: `find-similar` before writing, `top-offenders` after. Keep repo duplication at least 0.1 points under `max_duplication_percent` in `.deslop.toml` ([DESLOP-HEADROOM]); a change that eats the headroom removes duplication in the same commit
- Files < 500 LOC, functions < 20 LOC. FP: pure functions, named constants, ❌ placeholders

## Commands
`make help` + [`Makefile`](Makefile) first. Skills: `.agents/skills/<name>/SKILL.md`; area rules: `.agents/rules/<area>.md` (Claude reads them through the `.claude/rules` link, scoped by their `paths:`; other agents read the one matching the files they touch); then `node scripts/ci/link-skills.mjs`

## Architecture
- **Split repositories ([REPO-SPLIT]):** the package manager ([Nimblesite/osprey-packages](https://packages.ospreylang.dev/)), Perception ([Nimblesite/perception](https://perceptionsynth.studio/)), Osprey Native ([Nimblesite/osprey-native](https://ospreynative.dev/)), Osprey AI ([Nimblesite/osprey-ai](https://github.com/Nimblesite/osprey-ai)), Osprey Flutter ([Nimblesite/flosprey](https://github.com/Nimblesite/flosprey)) and the showcase examples ([Nimblesite/osprey-examples](https://github.com/Nimblesite/osprey-examples), run as canaries by `make split-canaries` [EXAMPLES-CANARY]) are their own public repositories. Nothing here depends on them except CI tests: CI runs only a handful of tests for each example app on Linux, macOS and Windows; the release reads Native only as a pinned, deployed workbench release that it bundles into the VSIX. A change here that breaks a canary is fixed on that repository's `main` first; while that `main` is red for a reason this repository cannot fix, its canary is tripped in [`scripts/ci/canary-breaker.txt`](scripts/ci/canary-breaker.txt) with its tracking issue ([REPO-SPLIT-CANARY-BREAKER]). 🔌 **Circuit breaker ([#561](https://github.com/Nimblesite/osprey/issues/561), critical):** app smoke canaries (`test-canary`, `test-apple` Canaries, `ci-windows` Canaries) are restored; VSIX workbench bundling stays suspended until `@osprey/workbench` ships for the new error model
- 📦 **Packages publish ONLY through GitHub Actions ([PACKAGE-HOSTED-PUBLISH-CI]):** every `src/osprey/packages/<name>` ships to the registry via [`publish-packages.yml`](.github/workflows/publish-packages.yml) from `main`; ❌ manual or local publishes. A package publishes only when its source changed since its last release ([PACKAGE-PUBLISH-ON-CHANGE]: the workflow skips an unchanged one); ❌ republishing an unchanged package
- **Every Osprey Native app lives in [Nimblesite/osprey-native](https://github.com/Nimblesite/osprey-native) ([REPO-SPLIT-NATIVE-APPS]):** its source, every test and its required CI. ospreylang CI runs only two smoke journeys per app per platform (`make canaries`). Moving an app out moves all of its tests into that repository's required CI in the same change: a test that lands nowhere is a deleted test. The proof workbench is one of them: the VSIX bundles it, but ❌ workbench code here, only the bundling scripts ([EDITOR-VSIX-WORKBENCH](docs/specs/tooling/EditorIntegration.md#workbench-in-the-vsix-editor-vsix-workbench))

