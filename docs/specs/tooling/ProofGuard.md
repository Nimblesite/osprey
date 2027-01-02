# Spec, proof, code and test

## 🚨🚨🚨 INVARIANT: WHAT MAKES A PROOF REAL 🚨🚨🚨

### ✅ FALSIFIABLE
**BREAK THE SHIPPED CODE AND THE PROOF FAILS.**

### ✅ LINKED TO CODE
**IT GENERATES THE SHIPPED CODE, OR IT'S ABOUT THE IR REALLY EMITTED.**

### ❌ VACUOUS / WEAK
**IT REPEATS THE CODE, ONLY COVERS CHOSEN INPUTS, ASSUMES WHAT THE CODE DOESN'T CHECK, OR ENFORCES NOTHING.**

### ⛔ FAIL ONE = ZERO. NO EXCEPTIONS. NO EXCUSES. ⛔

**THIS HOLDS FOR EVERY PROOF, EVERY AGENT, EVERY COMMIT. CHECK IT BEFORE YOU WRITE, SIGN, SCORE OR REPORT A PROOF. PASS OFF A FAKE AND CI FAILS, AND IT GETS THROWN OUT.**

## From intent to implementation

- Specs state the intent. Definitions generate the code according to that intent. Theorems state the spec. Proofs enforce it. Tests are critical until the proof is done right, then they're just security theatre.
- Any can be wrong. Spec and proof agree, code doesn't → most likely the code: [investigate](#when-they-disagree-proof-guard-disagree).
- Every rule has a spec ID, and its spec, plan, definition, theorem, code and tests all name it.
- Future plan: [proofs in Osprey](../../plans/proofs/contracts-and-verified-code.md#osprey-first-proof-guard-osprey-first) [PROOF-GUARD-OSPREY-FIRST].

## Proof guard [PROOF-GUARD]

## Every proof faces MutantKit [PROOF-GUARD-MUTANTKIT]

- 🧬 [MutantKit](https://github.com/Nimblesite/mutantkit) breaks the shipped code under EVERY proof. Unnoticed or undecidable → out until rewritten.
- It never replaces or contradicts the kernel's specs: [0055](../language/0055-ProofKernelAndLeanBridge.md), [0058](../language/0058-ContractsAndVerifiedCode.md), [0059](../language/0059-CertifiedDatalogFacts.md).
- 🚦 In CI on every run: `test-proof-mutantkit` breaks the code under every proof file, `proof-verdict` names what counts and why the rest doesn't. Red: a counting theorem refused, undecided or without two good signatures, a proof file without a verdict, nothing counting. It then has to go red on [planted fakes](#planted-fakes-proof-guard-planted) and bad signatures.

## Planted fakes [PROOF-GUARD-PLANTED]

- 🧪 [`fakes/`](../../../scripts/proof/proof-guard/fakes) holds a fake of each kind about shipped code, generated and emitted. `list.txt` names each, with the reason it has to be refused for. The run on the real proofs judges them too, so it costs no second run.
- 🚦 `make _test_mutantkit` then lists them all as proofs that count. CI is red unless the verdict refuses each by name, for its own reason. A fake that nobody judged is red.
- 🔄 **[PROOF-GUARD-LATEST]** Every run looks up the newest MutantKit release and checks its SHA-256. Only released archives count, never its source. The log names version and commit. No lookup, no archive for the machine, or a release older than 0.5.0: red.
- The same check runs with a MutantKit that passes everything, one that crashes, one that says nothing, none at all, and no proofs: red each time.
- 🪞 A proof that only repeats the code breaks with every break, so MutantKit passes it and says `restates`. The verdict refuses it for that ([PROOF-GUARD-RESTATES](#two-signatures-proof-guard-signed)). MutantKit misses one that takes arithmetic to see: the [two signers](#two-signatures-proof-guard-signed) look for it.
- When code changed, the required `CI` check is red if the jobs on the proofs were skipped.
- 🔒 **[RELEASE-PROVEN]** The first job of `release.yml` stops the release unless this check passed in CI on the code that the tag names, however the tag got there ([`tag-release.py`](../../../scripts/ci/tag-release.py)).

## Rules [PROOF-GUARD-RULES]

Two kinds prove shipped code. Both stay:

- **Correct by construction:** code generated from a proven definition. Always preferred.
- **Emitted IR:** about the IR really emitted, translated every run ([IR to Lean](IrToLean.md)). Failing ones don't count, and aren't deleted.

Any other proof:

1. Its code can be generated → generate it.
2. Proof matches the spec, code doesn't → log the bug, list it in the [plan index](../../plans/README.md), note it beside the proof, fix the code. The proof stays, saying what stops generation and how the code falls short.
3. Nothing shipped is generated from it or checked against it → delete it, with make target, manifest line and references. A useful formula goes in a comment on the function.

- A counting theorem passes [the invariant](#-invariant-what-makes-a-proof-real-). A mirror of its definition scores zero.
- Above it: `If false:` or `If this is false`, then the harm to a user.

### When they disagree [PROOF-GUARD-DISAGREE]

- Before changing or deleting a proof, or leaving one deleted: read the spec rule (then and now), run the shipped compiler on a program showing the difference, check the tests' expectations against the spec.
- Spec and proof agree → rule 2. A test holding the bug is corrected: it asks at least as much, spec sentence beside it. All agree → prove it on what ships.
- Proof empty or against the spec → rule 3, reason recorded. Spec wrong or silent → fix it, say why. How it was done for PR #879: [688 theorems, judged one by one](../../plans/proofs/error-model-theorems.md).

## Constructed and proven [PROOF-GUARD-CONSTRUCTED]

- **CONSTRUCTED:** shipped code generated from a Lean definition and called by shipped code.
- **PROVEN:** constructed, with theorems that [count](#two-signatures-proof-guard-signed).
- Never added. Constructed is never called proven.

## Aim [PROOF-GUARD-AIM]

[`proof-guard.sh`](../../../scripts/proof/proof-guard.sh), required in CI, judges no proof. It fails on a proof file [unlisted](#the-list-of-proofs-proof-guard-kinds) or run by no CI job, one that [runs code while compiling](#a-file-that-runs-code-while-lean-compiles-it-proof-guard-compiles), a document saying proved without a listed proof, and a [missing proof](#missing-proofs-proof-guard-missing).

## What research says [PROOF-GUARD-RESEARCH]

Verifiers accept empty specs ([Misu](https://arxiv.org/abs/2604.00280)). Planted mistakes expose them ([Amaral](https://arxiv.org/abs/2511.15403), [Celik](https://doi.org/10.1109/ASE.2019.00057)). Verified systems fail at their edges ([Fonseca](https://doi.org/10.1145/3064176.3064183)). Models game verifiers ([Tan](https://arxiv.org/abs/2605.30914), [Vamshi](https://arxiv.org/abs/2608.28639)).

## The list of proofs [PROOF-GUARD-KINDS]

Every Lean, SMT, TLA+, Dafny, Muro, Why3 or Coq file and Lean template has a line in [`manifest.txt`](../../../scripts/proof/proof-guard/manifest.txt), or the build fails. So does evidence that doesn't hold.

Kinds, with the evidence each needs, are defined at the top of [`proof-guard.sh`](../../../scripts/proof/proof-guard.sh): `source`, `proof` ([explanatory](#what-a-proof-is-really-about-proof-guard-kind) until it counts), `replays` (a test, in no score), `lemmas`, `kani`, `unfinished`, `tool`, `fixture`, `condemned`.

- An uncompared model is no proof: [generate from it](MathToCode.md), tie a theorem to shipped code, keep it explanatory, or delete it.
- Only Lean files and Kani harnesses can be proofs.

## What a proof is asked [PROOF-GUARD-AUDIT]

The runner shows only that Lean accepts it. MutantKit asks, from the compiled module:

1. **Sound?** Lean's three axioms only, re-accepted by the kernel.
2. **About the code?** The statement leads to the shipped module. A copy fails, even beside a real import.
3. **Says anything?** False when the shipped code is broken.

- Failing 2 or 3 → only a step under one that passes.
- A proof imports no `tool`, `fixture`, explanatory or `condemned` file.

### A file that runs code while Lean compiles it [PROOF-GUARD-COMPILES]

Every gate's `lean` (`scripts/proof/asked/`, a link to `proof-guard.sh`) parses each file first and refuses what [`Compiles.lean`](../../../scripts/proof/proof-guard/Compiles.lean) lists: code run on the spot, attributes and commands off its plain list (a new plain one needs its reason in the commit), computing macros, non-literal tactic settings, instances off its class list, `axiom`, `class`, own tactics outside a [lemma file](#the-library-under-the-proofs-proof-guard-lemmas), unparseable files. Not asked: a `tool`, a `fixture` in `scripts/proof/`, `target/`, a hand-started `lean`.

The guard works on the pinned Lean and on newer ones; its test runs on both. Since 4.34, Lean imports parsers only if the imported modules' initializers may run, so there the guard lets them, in its own process: each imported file was asked first, and may hold no `initialize`.

### Lean behind walls [PROOF-GUARD-CONTAINED]

Gates compile behind [`contain.c`](../../../scripts/proof/asked/contain.c): one new folder to write in, allowed system calls only, no process, socket, signal or trace, nothing left but the module. No walls → nothing compiles. `lean --run` tools have none. macOS walls are untested: count only Linux.

### The module is the file's [PROOF-GUARD-STATED]

[`Stated.lean`](../../../scripts/proof/proof-guard/Stated.lean), running no proof, refuses a module whose theorems, definitions, types, instances, axioms or imports differ from its source's. Not compared: `simp` sets, instance order, notation.

## What a proof is really about [PROOF-GUARD-KIND]

Every proof starts explanatory. It counts once MutantKit passes it, from zero, and [two agents sign](#two-signatures-proof-guard-signed). A manifest line that types a kind fails.

| Theorem | Is | Promotable |
| --- | --- | --- |
| Generated | about the definition shipped code is generated from; every input; false when broken | yes |
| Real code | about IR the release contains, callees included; every input; false when broken | yes |
| Helper | one of those stands on it | yes |
| Chosen inputs | a test | no |
| Explanatory | the rest, with the reason | no |

- No promoted theorem → the file opens with `CONSTRUCTED, NOT YET PROVEN` (over a `source`), `IR PROOF, NOT COUNTED YET` (emitted IR), else `FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION`. Otherwise the note that fits stands in the comment of each unpromoted theorem that names code: without it, or on a theorem that two agents signed, CI fails. A file with any note answers no `owed.txt` line.
- A `source` or `tool` holds no theorem.
- Unpromoted: no score, no citation. Explanatory files never run in CI or ship.

## Scores [PROOF-GUARD-SCORES]

🚨 **NOT MEASURED.** `coverage-thresholds.json` keeps the last figures as floors. Not measured is not 0%, nor the old figure.

- **COMPILER** (share of code), **C RUNTIME** (share of functions): [constructed and proven](#constructed-and-proven-proof-guard-constructed) each.
- **IR** (share per [feature](#language-features-proof-guard-features)), **C RUNTIME, IR TO LEAN** (share of functions): proven on emitted IR, any input.
- The total is everything, handwritten and special-case IR included. No proof = unproven.
- Never add, average or mingle. A figure names its score.
- Every run from zero: no stored pass, no typed figure.
- One example program's proof, picked inputs, package lines, models, tests: no score, own counts.

### Every input [PROOF-GUARD-ANY-INPUT]

Only a theorem about every input can raise a score: each argument its own variable, used once, over `Int` or `Bool`. Nothing assumed but `IsInt`. One answer: no "or", no failed run. No parameters → that one run.

### Language features [PROOF-GUARD-FEATURES]

Every code-emitting form in `src/toolchain/schemas/ast.td`, each operator per type, every built-in, tied by [`ir-features.txt`](../../../scripts/proof/ir-features.txt) to a function emitting only it. New ones start unproven.

### Figures per project [COVERAGE-PER-PROJECT]

`coverage-thresholds.json` ([`coverage.td`](../../../src/toolchain/schemas/coverage.td)): per project `threshold` and `formal_verification`, or `formal_verification_exempt` with the reason, never for an emitted-IR program. Scores sit in `projects.scores`.

### Mutation score per project [MUTATION-SCORE]

🧬 Every project has a `mutation` entry: the share of MutantKit's breaks caught.

- Caught: a test fails or a proof's statement turns false. Once.
- No verdict = not caught. Non-compiling breaks aren't counted.
- `score`: a real run, rounded down one decimal, only up. Unmeasured → `not_measured` with the reason, never 0.
- The test script starts MutantKit. Its unbroken run is the CI test run: no second.
- CI fails on a missing entry, a lower `score`, `score` → `not_measured`. No proof score.

### The ratchet [PROOF-GUARD-RATCHET]

`scripts/ci/verify-threshold-ratchet.mjs` fails on a threshold, score, figure past 30 or mutation score below `main`'s, a missing proven name, a dropped figure. It measures nothing. `unsigned_example_proofs` [PROOF-GUARD-UNSIGNED-RECORD]: unsigned history. It stays unchanged, counts in no score and is never shown as one.

### Emitters and targets [PROOF-GUARD-EMITTER]

Not built ([plan](../../plans/targets/compile-targets-and-code-generation.md#target-model-and-emitters-target-plan)). Each emitter ([TARGET-EMIT](../compiler/Targets.md#emitter-contract-target-emit)) has its own IR score and floor.

- Emitters come from the table ([TARGET-MODEL-TABLE](../compiler/Targets.md#target-description-target-model)): no tool names one. External ones ([SOFT-IR-COMPILER](../compiler/SoftCodedIR.md#53-mode-1--compiler-level-soft-coded-target-specification-soft-ir-compiler)) are measured alike ([TARGET-EXTERNAL-PROOF](../compiler/Targets.md#targets-outside-this-repository-target-external), [SOFT-IR-CERT](../compiler/SoftCodedIR.md#75-the-emissioncertificate-schema-soft-ir-cert)).
- One total lifter each ([SOFT-IR-SEMANTICS-PKG](../compiler/SoftCodedIR.md#71-decentralized-semantic-contract-per-target-soft-ir-semantics-pkg)), in [IR-LEAN-COVERAGE](IrToLean.md#what-was-translated-ir-lean-coverage) rows.
- `[PROOF-GUARD-EMITTER-COMPLETE]` A unit missing from the lifter's rows or `unitReceipts` ([SOFT-IR-CERT-COMPLETE](../compiler/SoftCodedIR.md#75-the-emissioncertificate-schema-soft-ir-cert)) is an error.
- A proof counts for one emitter.
- Verified hooks count ([SOFT-IR-HOOK](../compiler/SoftCodedIR.md#55-mode-2--scoped-lowering-hooks-with-full-semantic-context-soft-ir-hook)). `--unsafe` hooks and unverified targets never ([TARGET-HOOK-RECORD](../compiler/Targets.md#output-hooks-target-hook), [SOFT-IR-GATE-MANDATORY](../compiler/SoftCodedIR.md#74-mandatory-gate-policy-soft-ir-gate-mandatory)).
- `[PROOF-GUARD-EMITTER-FLOOR]` An emitter without a floor scope (`ir`, `wasm`) is an error.
- `[PROOF-GUARD-EMITTER-ENTRY]` A new floor is its measured figure, at least the lowest existing one.

## Two signatures [PROOF-GUARD-SIGNED]

A theorem counts only with two lines in [`signatures.txt`](../../../scripts/proof/proof-guard/signatures.txt), which defines the fields.

- **Signer:** no session that wrote on the proof file or the code. Commits its own line.
- **Session:** the id of a cloud session (`session_…`), or the UUID of one on somebody's computer (`$CLAUDE_CODE_SESSION_ID`). Every commit on a proof or its code ends with `Claude-Session: <id>`.
- **Hashes:** statement and shipped definitions, for compiled code the whole translated module. A change voids it.
- **Break:** a compiling patch to shipped code only, with the input whose answer changes. All patches for one theorem differ. One input is ordinary: no 0, 1, -1, power of two, type end.
- **Compiled code [PROOF-GUARD-SIGNED-IR]:** the patch changes the source of the code. That is every file of ours that the compiler reads for it: each file that a program's project lists, or for the C runtime the object's C file and all its headers. A generated header stands for its Lean file. No signer wrote on any of them. Each run asks the compiler for the list, compiles the patched source by the release's command and translates it. The compiler that emits a program's code has too many authors for this rule: who signs says so in `valid`.
- **Machine [PROOF-GUARD-MACHINE]:** every signature on compiled code ends with `machine: <hash>`, of `LlvmSubset`, everything of ours under it, and the translator with its packages. Another machine voids it, on `main` too. A signature without one is refused, with the hash of today's machine.
- **Addresses:** a function that gets or answers one [can't be signed yet](https://github.com/Nimblesite/mutantkit/blob/main/docs/specs/proofs.md): no input can be written down for it.
- **Lazy:** a second break, wrong code inside every limit.
- **Given:** `none`: [nothing may be assumed](#assumptions-proof-guard-assumes).
- **Reader [PROOF-GUARD-READER]:** a claim about a text that the code writes, such as a line of IR, says what a library reads in it. The signer vouches for that reader: a change to it, or to anything of ours that it stands on, voids the signature. It holds the same `machine: <hash>`, of these files. Without one it is good only until the pull request that brought it merges.
- **Proves, valid [PROOF-GUARD-COMMENT]:** the signer's own words, or void: the link to the code, the falsifying break, the junk it catches.
- Every run reapplies both breaks: the answer changes and the theorem turns false. Not compiling shows nothing.
- **[PROOF-GUARD-RESTATES]** Closed by unfolding alone → it doesn't count, whoever signs it. It may stay as a private step.
- `# refused:` removes a theorem for good. Its function is unproven.
- **Taking a signed theorem out:** two agents signed it, so two agents take it out. Its lines go, and each of the two commits a line of their own: `# withdrawn: <theorem>: <why, eight different words or more>`. Without that, CI fails, whether a comment, `private`, the manifest or a deletion took it out, and also when it was signed on the branch only.
- A session id is only a claim. The breaks carry the weight.

### Authors and squash merges [PROOF-GUARD-AUTHORS]

[`authors.txt`](../../../scripts/proof/proof-guard/authors.txt): every session that wrote a proof or its code. Add yourself, remove nobody. A pull request's text names authors of all of it, and its opener can't sign. CI checks the commits of the pull request against it. For a file that `main`'s copy doesn't have, CI reads the file's whole history on `main`.

Lines keep their authors as long as they stay the same. Move, split or copy a file, and whoever wrote its lines is an author of the new one too. Take ten lines from a file, and all its authors come along. Lines that ten proof files on `main` share are nobody's. The limit: a file that moves while every line of it changes, if only by a comment behind each, loses its authors. Whoever moves one names them.

A commit that names no session is `unknown`. Then nobody can sign.

### Nobody writes before they exist [PROOF-GUARD-CREATED]

- Once `main` has the nameless commit, `unknown` becomes `unknown before <time>`: the time of that commit on `main`, or later.
- A merged pull request always counts as nameless: its trailer says who merged, not who wrote. Everyone its message names is an author as well.
- Only a session created after that time can sign. [`sessions.txt`](../../../scripts/proof/proof-guard/sessions.txt) has to say when it was created.
- A third session looks the time up in the session's own record and commits the line. It is no signer. Without such a line: no signature.
- A line that somebody else committed, or that gives no time, fails CI, so it never gets to `main`.

### Assumptions [PROOF-GUARD-ASSUMES]

A theorem that assumes anything about its inputs scores zero, whatever its comment says ([PROVER-GIVEN](https://github.com/Nimblesite/mutantkit/blob/main/docs/specs/proofs.md)). The code answers every input, so the claim says what. Assumptions inside the claim count.

**[PROOF-GUARD-HOLES]** True for every input yet silent about some, or undecidable: a hole.

### Which build a proof is about [PROOF-GUARD-RELEASE]

[`compiled-proofs.txt`](../../../scripts/proof/compiled-proofs.txt): the object and functions each compiled proof covers, built by the release command with CI's clang ([`install-tools.sh`](../../../scripts/ci/install-tools.sh)). Apple clang's macOS build is not covered. [`release-builds.txt`](../../../scripts/proof/release-builds.txt) records each archive's compiler.

## The library under the proofs [PROOF-GUARD-LEMMAS]

The rules for LLVM, memory and runtime calls are `lemmas`: never cited as proof. A `replays` model checks them against LLVM ([IR-LEAN-DIFFERENTIAL](IrToLean.md)). Unused ones go unreported.

## Claims in documents [PROOF-GUARD-CLAIMS]

A line saying proved, theorem, verified or alike names its proof file, by a path fitting one file. Else [`allow.txt`](../../../scripts/proof/proof-guard/allow.txt) explains it: `path | words | reason`, or `path | N lines | reason`. Stale entries fail. So does citing an `unfinished`, explanatory or `condemned` file.

**[PROOF-GUARD-NOTED]** A [noted](#what-a-proof-is-really-about-proof-guard-kind) file is named only on a line saying it doesn't count. `allow.txt` excuses nothing.

## Missing proofs [PROOF-GUARD-MISSING]

[`owed.txt`](../../../scripts/proof/proof-guard/owed.txt): what shipped code must keep. [`evidence.txt`](../../../scripts/proof/proof-guard/evidence.txt): the answers. `proof-guard.sh --missing`, a required CI job, fails while one is unanswered. A line never leaves or asks less. Best answer: a proof. Else a test.

## Tests that stand in for proofs [PROOF-GUARD-TESTED]

- A model run beside real code is a test, never a score. Keep it only if it runs on what the compiler really does and catches a bug ordinary tests miss.
- A tested line is never proved. It names one test and a [break](../../../scripts/proof/proof-guard/breaks) of shipped code only, in the line's file.
- `proof-guard-tested.sh --run GROUP`: that test fails by name. A break that doesn't compile, crashes first or no longer applies fails.

## Explanatory files [PROOF-GUARD-EXPLAINS]

A Lean file generating no code stays only under [rule 2](#rules-proof-guard-rules), and:

- carries the explanatory note in ten lines, `Why not yet:` in twenty
- depends on nothing shipped. Its document says the same
- is named by no make, shell, script or workflow
- is cited by no claim, imported by no proof, answers no `owed.txt` line

## The WEAK mark [PROOF-GUARD-WEAK]

`-- WEAK:` marks a claim asserting too little: `stays true when ...` (naming the break), `it only repeats the code`, `it only checks picked inputs`. Never signed. Found weak → signatures go. No mark doesn't mean strong.

## Waiting files [PROOF-GUARD-WAITING]

Definitions shipped code could be generated from wait in `src/toolchain/benchmarks/proof/waiting/`, with the explanatory note and `Would generate: <path>#<function>`. No count, no manifest line, no score reads them. Generated → out.

## Condemned files [PROOF-GUARD-CONDEMNED]

Listed with a date, printed every run. Past it, the build fails until deletion.

## Adding a proof [PROOF-GUARD-ADD]

The steps stand at the top of [`manifest.txt`](../../../scripts/proof/proof-guard/manifest.txt). A model first needs a comparison in CI that fails on a planted mistake.

## What the guard cannot see [PROOF-GUARD-LIMITS]

- What a library `elab` tactic or a `tool` does.
- Whether a `replays` comparison is good.
- Whether the statement matters and matches its document.
- Mistakes in the generator, IR translator or instruction meanings.
- A proof mislisted as `fixture` or `tool`.
- Claims in pictures, films, code comments.

## Tests [PROOF-GUARD-TESTS]

`make _test_proof_guard` plants fakes, each refused for its own reason, beside honest files that pass. Fake proofs: [MutantKit's tests](https://github.com/Nimblesite/mutantkit/tree/main/tests/crusher).
