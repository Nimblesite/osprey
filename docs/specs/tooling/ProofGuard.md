# 🚨🚨🚨 INVARIANT: WHAT MAKES A PROOF REAL 🚨🚨🚨

# ✅ FALSIFIABLE
**BREAK THE SHIPPED CODE AND THE PROOF FAILS.**

# ✅ LINKED TO CODE
**IT GENERATES THE SHIPPED CODE, OR IT'S ABOUT THE IR REALLY EMITTED.**

# ❌ VACUOUS / WEAK
**IT REPEATS THE CODE, ONLY COVERS CHOSEN INPUTS, ASSUMES WHAT THE CODE DOESN'T CHECK, OR ENFORCES NOTHING.**

# ⛔ FAIL ONE = ZERO. NO EXCEPTIONS. NO EXCUSES. ⛔

**THIS HOLDS FOR EVERY PROOF, EVERY AGENT, EVERY COMMIT. CHECK IT BEFORE YOU WRITE, SIGN, SCORE OR REPORT A PROOF. PASS OFF A FAKE AND CI FAILS, AND IT GETS THROWN OUT.**

# Spec, proof, code and test

- Specs state the intent. Definitions generate the code. Theorems state the spec. Proofs enforce it. Tests are a security blanket.
- Any of them can be wrong. Spec and proof agree, code doesn't → most likely the code: [investigate](#when-they-disagree-proof-guard-disagree).
- Every rule has a spec ID, and its spec, plan, definition, theorem, code and tests all name it.
- Future plan: [proofs in Osprey](../../plans/proofs/contracts-and-verified-code.md#osprey-first-proof-guard-osprey-first) [PROOF-GUARD-OSPREY-FIRST].

# Proof guard [PROOF-GUARD]

## Every proof faces MutantKit [PROOF-GUARD-MUTANTKIT]

- 🧬 [MutantKit](https://github.com/Nimblesite/mutantkit) breaks the shipped code under EVERY proof. Unnoticed or undecidable → out until rewritten.
- It fits the kernel's specs ([0055](../language/0055-ProofKernelAndLeanBridge.md), [0058](../language/0058-ContractsAndVerifiedCode.md), [0059](../language/0059-CertifiedDatalogFacts.md)), never replaces or contradicts them.
- 🚨 Its job [isn't in CI yet](../../plans/tooling/mutation-testing.md): a green build says nothing about any proof.

## Rules [PROOF-GUARD-RULES]

Two kinds prove shipped code, and both stay:

- **Correct by construction:** the code is generated from the proof. Always preferred.
- **Emitted IR:** about the IR really emitted, translated on every run ([IR to Lean](IrToLean.md)). One that fails doesn't count, and isn't deleted.

Any other proof:

1. Its code can be generated → generate it.
2. Code doesn't match, proof matches the spec → log the bug, list it in the [plan index](../../plans/README.md), note it beside the proof, fix the code. The proof stays, with what stops generation and how the code falls short.
3. Nothing shipped is generated from it or checked against it → delete it with its make target, manifest line and references. A useful formula goes in a comment on the function.

- A theorem that counts passes [the invariant](#-invariant-what-makes-a-proof-real-). A mirror of its definition scores zero, however many breaks kill it.
- Above it, a line starting `If false:` or `If this is false` says what goes wrong for a user.

### When they disagree [PROOF-GUARD-DISAGREE]

- Before changing or deleting a proof that doesn't match the code: read the spec rule (then and now), run the shipped compiler on a program that shows the difference, check what the tests expect against the spec.
- Spec and proof agree → rule 2, and a test that held the bug is corrected: it asks at least as much, with its spec sentence beside it. All agree → prove it on what ships.
- Proof says nothing or contradicts the spec → rule 3, reason recorded. Spec wrong or silent → fix the spec, say why.

## Constructed and proven [PROOF-GUARD-CONSTRUCTED]

| Score | Counts |
| --- | --- |
| CONSTRUCTED | shipped code the generator writes from a Lean definition, and that shipped code calls |
| PROVEN | constructed code whose definitions have theorems that [count](#two-signatures-proof-guard-signed) |

Never added. Constructed is never called proven.

## Aim [PROOF-GUARD-AIM]

[`proof-guard.sh`](../../../scripts/proof/proof-guard.sh), required in CI, fails the build on:

- a proof file without a [list](#the-list-of-proofs-proof-guard-kinds) line, or that no CI job runs
- a proof file that [runs code while compiling](#a-file-that-runs-code-while-lean-compiles-it-proof-guard-compiles)
- a document that says proved and names no listed proof
- a [missing proof](#missing-proofs-proof-guard-missing)

It judges no proof.

## What research says [PROOF-GUARD-RESEARCH]

Verifiers accept specs that say nothing ([Misu 2026](https://arxiv.org/abs/2604.00280)). Planted mistakes expose them ([Amaral 2026](https://arxiv.org/abs/2511.15403), [Celik 2019](https://doi.org/10.1109/ASE.2019.00057)). Verified systems fail where checked code meets the rest ([Fonseca 2017](https://doi.org/10.1145/3064176.3064183)). Models game verifiers and hide `sorry` ([Tan 2026](https://arxiv.org/abs/2605.30914), [Vamshi 2026](https://arxiv.org/abs/2608.28639)).

## The list of proofs [PROOF-GUARD-KINDS]

Every Lean, SMT, TLA+, Dafny, Muro, Why3 or Coq file, and every Lean template, has one line in [`manifest.txt`](../../../scripts/proof/proof-guard/manifest.txt): `path | kind | evidence | runner`. No line, or evidence that doesn't hold, fails.

| Kind | Is | Evidence |
| --- | --- | --- |
| `source` | Lean a package is built from | a file that uses it |
| `proof` | theorems, [explanatory](#what-a-proof-is-really-about-proof-guard-kind) until they count | the `source` file or IR gate they're held against, else [the document that shows it](#explanatory-files-proof-guard-explains) |
| `replays` | a model compared with the real thing: a test, in no score | `table;test`, a comparing script, or `script;Printer.lean` |
| `lemmas` | library under other proofs | its module name |
| `kani` | Rust harnesses in a shipped crate | its `Cargo.toml` |
| `unfinished` | harnesses Kani hasn't finished, never cited | its `Cargo.toml` |
| `tool` | a Lean program no proof imports | its purpose |
| `fixture` | test input | the test naming it |
| `condemned` | proves nothing, awaits deletion | why it's still here |

- A model nothing compares with the code is no proof: [generate from it](MathToCode.md), tie a theorem to shipped code, keep it explanatory, or delete it.
- Only Lean files and Kani harnesses can be proofs.

## What a proof is asked [PROOF-GUARD-AUDIT]

The runner only shows Lean accepts it. MutantKit asks each theorem, from the compiled module:

1. **Sound?** Lean's three axioms only, and the kernel accepts every declaration again.
2. **About the code?** The statement leads to the shipped module. A copy fails, even beside a real import.
3. **Says anything?** False when the shipped code is broken.

- Failing 2 or 3, it stays only as a step under one that passes.
- A proof imports no `tool`, `fixture`, explanatory or `condemned` file.

### A file that runs code while Lean compiles it [PROOF-GUARD-COMPILES]

In every gate, `scripts/proof/asked/` reads each file with Lean's parser before compiling it, and refuses what [`Compiles.lean`](../../../scripts/proof/proof-guard/Compiles.lean) lists: code run on the spot, attributes and commands off its plain list, computing macros, non-literal tactic settings, instances off its class list, `axiom`, `class`, own tactics outside a [lemma file](#the-library-under-the-proofs-proof-guard-lemmas), and unparseable files. Not asked: a `tool`, a `fixture` in `scripts/proof/`, files in `target/`, a `lean` started by hand.

### Lean behind walls [PROOF-GUARD-CONTAINED]

Every gate compiles behind [`contain.c`](../../../scripts/proof/asked/contain.c): writes only in one new folder, allowed system calls only, no process, socket, signal or trace, and nothing left but the module. Walls can't be kept → nothing compiles. A `tool` under `lean --run` has none. The macOS walls are untested: count only Linux.

### The module is the file's [PROOF-GUARD-STATED]

[`Stated.lean`](../../../scripts/proof/proof-guard/Stated.lean), running no proof, compares each compiled module with its source, and refuses a different or missing theorem, definition, type or instance, an extra declaration or axiom, or another import. Not compared: what a module hands later files beside declarations (`simp` sets, instance order, notation).

## What a proof is really about [PROOF-GUARD-KIND]

Every proof starts explanatory. It counts once MutantKit passes it, from zero, and [two agents sign](#two-signatures-proof-guard-signed). Nobody types a kind: a manifest line with one fails.

| Theorem | Is | Promotable |
| --- | --- | --- |
| Generated | about the definition shipped code is generated from, every input, false when broken | yes |
| Real code | about IR the release contains, callees included, every input, false when broken | yes |
| Helper | one of those stands on it | yes |
| Chosen inputs | a test | no |
| Explanatory | everything else, with the reason | no |

- A file with no promoted theorem opens with its note: `CONSTRUCTED, NOT YET PROVEN` (over a `source`), `IR PROOF, NOT COUNTED YET` (emitted IR), else `FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION`. Otherwise that last note stands on each unpromoted theorem.
- A noted file answers no `owed.txt` line. A `source` and a `tool` hold no theorem.
- Unpromoted: no score, no citation. An explanatory file never runs in CI or ships.

## Scores [PROOF-GUARD-SCORES]

🚨 **NOT MEASURED.** `coverage-thresholds.json` keeps the last figures as floors. Not measured is not 0%, and not the old figure.

- **COMPILER** (share of code) and **C RUNTIME** (share of functions): [constructed and proven](#constructed-and-proven-proof-guard-constructed) each.
- **IR** (share of IR per [feature](#language-features-proof-guard-features)) and **C RUNTIME, IR TO LEAN** (share of functions): proven on emitted IR, any input.
- The total is everything. No proof = unproven.
- Never add, average or mingle. A figure names its score.
- Every run starts from zero: no stored pass, no typed figure.
- One example program's proof, picked inputs, package lines, models and tests raise no score: each has its own count.

### Every input [PROOF-GUARD-ANY-INPUT]

Only such a theorem raises a score: each argument its own variable, used once, over `Int` or `Bool`; nothing assumed but `IsInt` for 64-bit; one answer, no "or", no failed run. No parameters → that one run.

### Language features [PROOF-GUARD-FEATURES]

Every code-emitting form in `src/toolchain/schemas/ast.td`, each operator per type, every built-in. [`ir-features.txt`](../../../scripts/proof/ir-features.txt) ties each to a function emitting only it. A new feature starts unproven.

### Figures per project [COVERAGE-PER-PROJECT]

`coverage-thresholds.json`, shaped by [`coverage.td`](../../../src/toolchain/schemas/coverage.td): per project a test `threshold` and `formal_verification`, or `formal_verification_exempt` with the reason (never for an emitted-IR program). `projects.scores` holds each score.

### Mutation score per project [MUTATION-SCORE]

🧬 Every project has a `mutation` entry: the share of MutantKit's breaks that are caught.

- Caught = a test fails or a proof's statement turns false. Counted once.
- No verdict = not caught. A break that doesn't compile isn't counted.
- `score`: a real run, rounded down one decimal, only up. Unmeasured → `not_measured` with the reason, never 0.
- The project's test script starts MutantKit, whose unbroken run is the CI test run. No second run.
- CI fails on no entry, a lower `score`, or `score` → `not_measured`. It is no proof score.

### The ratchet [PROOF-GUARD-RATCHET]

`scripts/ci/verify-threshold-ratchet.mjs` compares with `main` and fails on a lowered threshold, score, figure past 30 or mutation score, a missing proven name, a dropped figure. It measures nothing. `unsigned_example_proofs` [PROOF-GUARD-UNSIGNED-RECORD] is unsigned history: in no score, never shown as one.

### Emitters and targets [PROOF-GUARD-EMITTER]

Specified, not built ([plan](../../plans/targets/compile-targets-and-code-generation.md#target-model-and-emitters-target-plan)). Each emitter ([TARGET-EMIT](../compiler/Targets.md#emitter-contract-target-emit)) has its own IR score and floor.

- Emitters come from the target table ([TARGET-MODEL-TABLE](../compiler/Targets.md#target-description-target-model)), external ones ([SOFT-IR-COMPILER](../compiler/SoftCodedIR.md#53-mode-1--compiler-level-soft-coded-target-specification-soft-ir-compiler)) measured alike ([TARGET-EXTERNAL-PROOF](../compiler/Targets.md#targets-outside-this-repository-target-external), [SOFT-IR-CERT](../compiler/SoftCodedIR.md#75-the-emissioncertificate-schema-soft-ir-cert)).
- One total lifter each ([SOFT-IR-SEMANTICS-PKG](../compiler/SoftCodedIR.md#71-decentralized-semantic-contract-per-target-soft-ir-semantics-pkg)), in [IR-LEAN-COVERAGE](IrToLean.md#what-was-translated-ir-lean-coverage) rows.
- `[PROOF-GUARD-EMITTER-COMPLETE]` Every emitted unit is in the lifter's rows and the certificate's `unitReceipts` ([SOFT-IR-CERT-COMPLETE](../compiler/SoftCodedIR.md#75-the-emissioncertificate-schema-soft-ir-cert)), or it's an error.
- A proof counts for one emitter.
- Verified hooks count ([SOFT-IR-HOOK](../compiler/SoftCodedIR.md#55-mode-2--scoped-lowering-hooks-with-full-semantic-context-soft-ir-hook)). `--unsafe` ones and unverified targets never ([TARGET-HOOK-RECORD](../compiler/Targets.md#output-hooks-target-hook), [SOFT-IR-GATE-MANDATORY](../compiler/SoftCodedIR.md#74-mandatory-gate-policy-soft-ir-gate-mandatory)).
- `[PROOF-GUARD-EMITTER-FLOOR]` One floor scope per shipped emitter (`ir`, `wasm`), or it's an error.
- `[PROOF-GUARD-EMITTER-ENTRY]` A new emitter's floor is its measured figure, at least the lowest existing floor.

## Two signatures [PROOF-GUARD-SIGNED]

A theorem counts only with two signatures in [`signatures.txt`](../../../scripts/proof/proof-guard/signatures.txt), which defines the fields.

- **Signer:** a session that wrote neither proof nor code, committing its own line.
- **Hashes:** statement and shipped definitions. Either changes → void.
- **Break:** a patch to shipped code only, compiling, different from the other signer's, with the input whose answer it changes. One changes an ordinary input (no 0, 1, -1, power of two, type end).
- **Lazy:** a second break, wrong code inside every limit.
- **Given:** each [assumption](#assumptions-proof-guard-assumes) and the shipped check behind it, read by the signer.
- **Proves, valid [PROOF-GUARD-COMMENT]:** in the signer's own words, or void.
- Every run reapplies both breaks: the answer changes and the theorem turns false. Merely not compiling shows nothing. No run does this yet.
- **[PROOF-GUARD-RESTATES]** A theorem closed by unfolding alone counts only if both signatures end `| adds: <what it says beyond the code>`.
- **Refused:** `# refused:` takes a theorem out for good. Its function is unproven.
- A session id is only a claim: the breaks carry the weight.

### Authors and squash merges [PROOF-GUARD-AUTHORS]

[`authors.txt`](../../../scripts/proof/proof-guard/authors.txt) names every session that wrote a proof or its code. Add yourself, remove nobody. `unknown` stays, and voids signatures. A session named in a pull request's text authored all of it, and whoever opens one can't sign for it. Nothing in CI checks this yet.

### Assumptions [PROOF-GUARD-ASSUMES]

A theorem assuming what shipped code isn't shown to check scores zero. `Given <assumption>: <theorem>` or `<path>#<function>` above it names the check, matching the signature's `given:`. It fails when that names nothing, unshipped code, a theorem not about shipped code or resting on this one, or a rule nothing calls. An assumption inside the claim counts too.

**[PROOF-GUARD-HOLES]** A statement true for every input that says nothing about some, or can't be decided, has a hole.

### Which build a proof is about [PROOF-GUARD-RELEASE]

[`compiled-proofs.txt`](../../../scripts/proof/compiled-proofs.txt) names the object and functions each compiled proof is about, built with the release command and CI's clang ([`install-tools.sh`](../../../scripts/ci/install-tools.sh)). macOS ships Apple clang's output: not covered. [`release-builds.txt`](../../../scripts/proof/release-builds.txt) records each archive's compiler.

## The library under the proofs [PROOF-GUARD-LEMMAS]

The shared rules for LLVM, memory and runtime calls are `lemmas`: no proof of the compiler, never cited. A `replays` model checks them against LLVM ([IR-LEAN-DIFFERENTIAL](IrToLean.md)). Nothing reports unused ones yet.

## Claims in documents [PROOF-GUARD-CLAIMS]

A line saying proved, theorem, verified or the like names its proof file, by a path fitting one file. Otherwise [`allow.txt`](../../../scripts/proof/proof-guard/allow.txt) explains it: `path | words | reason`, or `path | N lines | reason` for a document about proofs. A stale entry fails. So does citing an `unfinished`, explanatory or `condemned` file.

**[PROOF-GUARD-NOTED]** A [noted](#what-a-proof-is-really-about-proof-guard-kind) file is named only on a line saying it doesn't count. `allow.txt` excuses nothing here.

## Missing proofs [PROOF-GUARD-MISSING]

[`owed.txt`](../../../scripts/proof/proof-guard/owed.txt) names what shipped code must keep, [`evidence.txt`](../../../scripts/proof/proof-guard/evidence.txt) the answers. `proof-guard.sh --missing`, its own required CI job, fails while a line has none. A line never leaves or asks for less. A proof is the best answer, else a test.

## Tests that stand in for proofs [PROOF-GUARD-TESTED]

- A check running a model beside real code is a test, never a score. Keep it only if it runs on what the compiler really does and catches a bug ordinary tests miss.
- A tested line is never proved. Its answer names one test and a [break](../../../scripts/proof/proof-guard/breaks) of shipped code only, in the file the line is about.
- `proof-guard-tested.sh --run GROUP` wants that test to fail by name. A break that doesn't compile, crashes first or no longer applies fails.

## Explanatory files [PROOF-GUARD-EXPLAINS]

A Lean file generating no code stays only under [rule 2](#rules-proof-guard-rules), and:

- its first ten lines carry the explanatory note, its first twenty `Why not yet:`
- it depends on nothing that ships, and its document says the same
- no make, shell, script or workflow names it
- no claim cites it, no proof imports it, it answers no `owed.txt` line

## The WEAK mark [PROOF-GUARD-WEAK]

`-- WEAK:` marks a claim asserting too little: `stays true when ...` (names the break), `it only repeats the code`, `it only checks picked inputs`. Never signed. A signed one found weak loses its signatures. The marks are a minimum: no mark doesn't mean strong.

## Waiting files [PROOF-GUARD-WAITING]

A definition shipped code could be generated from waits in `src/toolchain/benchmarks/proof/waiting/`, opening with the explanatory note and `Would generate: <path>#<function>`. It can't count, be listed in the manifest or be read by a score. Generated → it moves out.

## Condemned files [PROOF-GUARD-CONDEMNED]

Listed with a date and printed every run. After the date the build fails until it's deleted.

## Adding a proof [PROOF-GUARD-ADD]

1. State the theorem about shipped code: the emitted module, or the Lean a package is built from.
2. Check it in a gate that refuses broken code.
3. Add its `manifest.txt` line, the gate's make target as runner, named in a workflow.
4. Answering `owed.txt`? Add `name | proved | proof file` to `evidence.txt`.
5. Run `make _ci-contracts`, the make target, then MutantKit.

A model needs a comparison first: print its answers, compare them in CI, plant a mistake.

## What the guard cannot see [PROOF-GUARD-LIMITS]

- What an `elab` tactic of the library, or a `tool`, does beyond its walls.
- Whether a `replays` comparison is a good one.
- Whether the statement matters and matches the document's sentence.
- Mistakes in the generator, the IR translator or an instruction's meaning.
- A proof mislisted as `fixture` or `tool`.
- Claims in pictures, films and code comments.

## Tests [PROOF-GUARD-TESTS]

`make _test_proof_guard` plants fakes, each refused for its own reason, beside honest files that pass. Fake proofs are [MutantKit's tests](https://github.com/Nimblesite/mutantkit/tree/main/tests/crusher).
