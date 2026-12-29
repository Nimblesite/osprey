# 🚨🚨🚨 INVARIANT: WHAT MAKES A PROOF REAL 🚨🚨🚨

# ✅ FALSIFIABLE
**BREAK THE SHIPPED CODE AND THE PROOF FAILS.**

# ✅ LINKED TO CODE
**IT GENERATES THE SHIPPED CODE, OR IT'S ABOUT THE IR REALLY EMITTED.**

# ❌ VACUOUS / WEAK
**IT REPEATS THE CODE, ONLY COVERS CHOSEN INPUTS, ASSUMES WHAT THE CODE DOESN'T CHECK, OR ENFORCES NOTHING.**

# ⛔ FAIL ONE = ZERO. NO EXCEPTIONS. NO EXCUSES. ⛔

**THIS HOLDS FOR EVERY PROOF, EVERY AGENT, EVERY COMMIT. CHECK IT BEFORE YOU WRITE, SIGN, SCORE OR REPORT A PROOF. PASS OFF A FAKE AND CI FAILS, AND IT GETS THROWN OUT.**

# Who decides

1. **Specs** specify the intended behaviour. Every rule has a spec ID.
2. **Definitions** generate the shipped code, so it's correct by construction.
3. **Theorems** state the spec's rules about the code that ships. **Proofs** enforce them.
4. **Tests** are a security blanket on top.

**Future plan, Osprey first [PROOF-GUARD-OSPREY-FIRST]:** definitions, theorems and proofs written in Osprey, and linked to the code that ships on every build. Lean only where Osprey can't express it. Not there yet: Osprey's kernel checks theorems written in Osprey, but nothing links them to the shipped code. Until that link exists, the proofs that count go through Lean ([0058](../language/0058-ContractsAndVerifiedCode.md), [plan](../../plans/proofs/contracts-and-verified-code.md#osprey-first-proof-guard-osprey-first)).

The spec ID threads it all together: the spec, plans, definitions, theorems, code and tests for a rule all name its ID.

So [the spec decides](#proof-against-code-the-spec-decides-proof-guard-spec-decides): a proof that matches the spec while the code doesn't points at a bug in the code.

# Proof guard [PROOF-GUARD]

## Every proof faces MutantKit [PROOF-GUARD-MUTANTKIT]

🧬 **EVERY proof is exposed to [MutantKit](https://github.com/Nimblesite/mutantkit). No exceptions.** It changes the shipped code, and the proof has to fail. A proof that doesn't notice, or that can't be decided, is out until it is rewritten.

- **The proof kernel stays the truth.** MutantKit fits [its spec](../language/0055-ProofKernelAndLeanBridge.md), [contracts](../language/0058-ContractsAndVerifiedCode.md) and [Datalog facts](../language/0059-CertifiedDatalogFacts.md), and never replaces or contradicts them.
- 🚨 **No check in CI judges a proof yet.** MutantKit's job is not in, and the old score tool is deleted. Lean accepting a proof doesn't show that it is real, so a green build says nothing about any proof. [What is missing](../../plans/tooling/mutation-testing.md).

## Rules [PROOF-GUARD-RULES]

Two categories prove shipped code, and both stay:

- **Correct by construction:** the code is generated from the proof. Always preferred.
- **Emitted IR:** the proof is about the IR that's really emitted, from the compiler or the C runtime, translated to Lean on every run ([IR to Lean](IrToLean.md)). One that fails the three checks below doesn't count, and isn't deleted.

Every other proof, such as one about a handwritten model:

1. **Its code can be generated:** generate it.
2. **Code doesn't match, and the proof matches the spec:** log the bug, list it in the [plan index](../../plans/README.md), note it beside the proof, and fix the code. The proof stays.
3. **Nothing that ships is generated from it or checked against it:** delete it with its make target, manifest line and every reference. Where its formula helps a reader, write it in a comment on the function.

### Proof against code: the spec decides [PROOF-GUARD-SPEC-DECIDES]

**A proof that matches the written spec while the code doesn't: the code is probably wrong. Investigate the code.** The spec decides. Not the code, and not the tests: a passing test may expect the wrong answer.

Before anyone deletes a proof, or leaves one deleted, for not matching the code:

1. Read the spec rule the theorem names, as it stood when the proof was written and as it stands today.
2. Read what the shipped code does, then run the shipped compiler on a program that would show the difference. Reading is not enough.
3. Check what the tests of that code expect against the spec. A test that guards a bug is corrected to what the spec says: it asks at least as much as before, and has its spec sentence beside it.

What comes of it:

- **Proof matches the spec, code doesn't:** rule 2. Log the bug with the program that shows it, fix the code, then prove the rule on what ships.
- **All three agree:** a rule the code keeps and nothing guards. Prove it on what ships.
- **Proof doesn't match the spec, or says nothing:** rule 3, with the reason written down.
- **The spec is silent or contradicts itself:** say so, and fix the spec first.

A proof in neither category stays only under rule 2: a rare exception, analysed until it is shown to be more correct than the code. Beside it: what stops the generation, and exactly how the code falls short.

Every theorem that counts also has to pass [the invariant](#-invariant-what-makes-a-proof-real-) at the top of this page. A mirror of its definition scores zero, however many breaks kill it.

A theorem that wants to count has a line in the comment right above it that starts with `If false:` or `If this is false` and says in plain words what goes wrong for a user.

## Constructed and proven [PROOF-GUARD-CONSTRUCTED]

Two scores for the compiler, the C runtime and the packages. They are never added, and constructed code is never called proven.

- **CONSTRUCTED:** shipped code that the generator writes from a Lean definition and that shipped code calls.
- **PROVEN:** the constructed code whose definitions also have theorems that [count](#two-signatures-proof-guard-signed). A mirror or an empty claim doesn't count.

## Aim [PROOF-GUARD-AIM]

**Status:** the lists and the documents are checked by [`scripts/proof/proof-guard.sh`](../../../scripts/proof/proof-guard.sh), required in CI. Proofs are judged by MutantKit alone, whose job [is not in CI yet](#every-proof-faces-mutantkit-proof-guard-mutantkit).

A proof is worth something only when it is about the code people run. A fake one looks the same from outside: the prover says yes, the document says "proved", and the theorem is about a copy of the code that somebody typed by hand. The guard fails the build when:

- a proof file has no line in [the list](#the-list-of-proofs-proof-guard-kinds), or no CI job runs it
- a proof file [runs code while Lean compiles it](#a-file-that-runs-code-while-lean-compiles-it-proof-guard-compiles)
- a document says something is proved and names no listed proof
- a proof that shipped code needs [is missing](#missing-proofs-proof-guard-missing)

**It judges no proof.** Whether one is about the code and says something is for MutantKit to find out.

## What research says [PROOF-GUARD-RESEARCH]

A prover that says yes has checked a statement, not what somebody hoped it says. Studies keep finding the difference:

| Finding | Source | What follows |
| --- | --- | --- |
| Of 14,936 specifications that a verifier had accepted, 22.7 % said nothing about the result. | [Misu et al., 2026][misu] | The third [question](#what-a-proof-is-asked-proof-guard-audit): does it say anything? |
| Plant a mistake in the code. When everything still verifies, the specification is too weak. This found weak ones in real Dafny and Coq projects. | [Amaral et al., 2026][mutdafny]; [Celik et al., 2019][mcoq] | MutantKit breaks the code for every proof, and every gate plants mistakes. |
| Three systems with machine-checked proofs still had 16 bugs, mostly where checked code meets the rest. | [Fonseca et al., 2017][fonseca] | The second question: is it about the code that runs? A model of the code is not. |
| Trained to please a verifier, language models use weak specifications instead of solving the task. | [Tan, 2026][tan] | A person reads the statement. No tool can say whether it [says enough](#what-the-guard-cannot-see-proof-guard-limits). |
| They also write proofs that compile, pass a text search for `sorry` and still rest on it. | [Vamshi and Yang, 2026][vamshi] | Lean's kernel has to say what a proof rests on. A text search is no answer. |

[misu]: https://arxiv.org/abs/2604.00280 "Misu, Lopes, Ma, Li, Lahiri: Spec-Harness: Assessing and Guiding LLM-Synthesized Formal Specifications Beyond Verifiability. 2026"
[mutdafny]: https://arxiv.org/abs/2511.15403 "Amaral, Mendes, Campos: MutDafny: A Mutation-Based Approach to Assess Dafny Specifications. ICSE 2026"
[mcoq]: https://doi.org/10.1109/ASE.2019.00057 "Celik, Palmskog, Parovic, Gallego Arias, Gligoric: Mutation Analysis for Coq. ASE 2019"
[fonseca]: https://doi.org/10.1145/3064176.3064183 "Fonseca, Zhang, Wang, Krishnamurthy: An Empirical Study on the Correctness of Formally Verified Distributed Systems. EuroSys 2017"
[tan]: https://arxiv.org/abs/2605.30914 "Tan: Automating Formal Verification with Reinforcement Learning and Recursive Inference. Master's thesis, 2026"
[vamshi]: https://arxiv.org/abs/2608.28639 "Vamshi, Yang: Reward-Oracle MCTS for Formal Theorem Proving: Sample-Efficient Search and the Need for Kernel-Level Proof Auditing. 2026"

## The list of proofs [PROOF-GUARD-KINDS]

Every proof file has one line in [`manifest.txt`](../../../scripts/proof/proof-guard/manifest.txt): `path | kind | evidence | runner`. A proof file is any Lean, SMT, TLA+, Dafny, Muro, Why3 or Coq file, and any template of a Lean file. A proof file without a line fails the build. So does a line whose evidence does not hold.

| Kind | What the file is | Evidence |
| --- | --- | --- |
| `source` | Lean that ships: a package is built from this very file. | A file that uses it. |
| `proof` | Theorems. They are [explanatory](#what-a-proof-is-really-about-proof-guard-kind) until they count. | What they are held against: a `source` file, or the script that emits IR and checks them on it. For a file that is held against nothing, [the document that shows it](#explanatory-files-proof-guard-explains). |
| `replays` | A test, and no proof of the code: a model whose answers are compared with the real thing. It enters no score. | `table;test`, the table the model prints and the test that reads it. Or a script that runs the model and compares what it prints. Or `script;Printer.lean`, when another file prints the model's answers. |
| `lemmas` | A library file: definitions and lemmas that other proofs stand on. | Its Lean module name. |
| `kani` | Rust proof harnesses inside a shipped crate. | The crate's `Cargo.toml`. |
| `unfinished` | Harnesses Kani has not finished. No document may cite them. | The crate's `Cargo.toml`. |
| `tool` | A program written in Lean, which no proof imports. | What it is for. |
| `fixture` | Test input, such as a theorem the kernel must accept or refuse. | The test that names it. |
| `condemned` | A file that proves nothing about shipped code and is waiting to be deleted. | Why it is still here. |

A model that nothing compares with the code is no proof. In order of preference: [generate the shipped code from it](MathToCode.md), tie a theorem to the shipped code instead, keep it as an [explanatory file](#explanatory-files-proof-guard-explains) when it teaches something, or delete it. Only Lean files and Kani harnesses can be listed as proofs, because no tool here can judge another prover's.

## What a proof is asked [PROOF-GUARD-AUDIT]

The runner on a proof's line is the make target or script that has Lean check it in CI. That shows that Lean accepts the proof, and no more. **Nothing in CI asks the rest yet.** [MutantKit](#every-proof-faces-mutantkit-proof-guard-mutantkit) has to ask it of every theorem, from the compiled module and not from its text:

1. **Is it sound?** It rests on Lean's own three axioms only, and Lean's kernel accepts every declaration again from nothing.
2. **Is it about the code?** The statement leads to the shipped module. A theorem about a copy fails, even beside a real import.
3. **Does it say anything?** It becomes false when the shipped code is broken. `f x = f x` never does.

A theorem that fails the second or third question may stay only as a step in the proof of one that passes. A proof may not import a `tool`, a `fixture`, an explanatory or a `condemned` file.

### A file that runs code while Lean compiles it [PROOF-GUARD-COMPILES]

A `run_cmd` runs while Lean compiles the file and leaves nothing in the compiled one. It could make its own source look clean, or change an answer, a signature or the guard. Three things stand against it, and none is enough alone: the file is read before it is compiled, [Lean compiles it behind walls](#lean-behind-walls-proof-guard-contained), and [what comes out is compared with the source](#the-module-is-the-files-proof-guard-stated).

`Compiles.lean` reads the file with Lean's own parser and runs none of it. In every gate, the `lean` and `lake` on the `PATH` are those in `scripts/proof/asked/`, which ask about each of our files right before the real Lean compiles it, imports first. It refuses:

- in every file, what runs on the spot: `run_cmd`, `run_elab`, `run_meta`, `run_tac`, `by_elab`, `#eval`, `#guard`, `#guard_msgs`, `initialize`, `unsafe`, `extern`, `native_decide`, `decide +native`, `bv_decide` and the names behind them (`reduceBool`, `ofReduceBool`, `RealWorld`, `unsafeBaseIO`), also inside a macro;
- every attribute and every command that isn't on a short list of plain ones. So `@[implemented_by]`, `@[csimp]` and `@[export]` are out, and so is whatever a library adds next. Need another plain one? Add it to `plain` or `commands`, with its reason in the commit;
- a macro that works out what it writes. One quotation, filled in with what the macro was given, is fine;
- a tactic's setting that is anything but `true`, `false`, a plain number or a `{ … }` of these: Lean runs what stands there to learn its value, and a `.name` too can be the file's own;
- an instance that Lean could work out such a number or `true` with: only the classes on the list `classes` may have one, and `Coe` only to a type that the file makes. Nothing may take the name `true`, `false` or that of such a class;
- `axiom` and `class`;
- in a proof file, a command, term or tactic of its own (`elab`, `simproc` and the like). A [lemma file](#the-library-under-the-proofs-proof-guard-lemmas) may have one: some of the shared tactics are written that way;
- a file that Lean can't parse, or whose imports are missing: nothing knows what such a file runs.

Words in a comment or a text are not refused.

Two kinds of file are not asked. A `tool`, and a `fixture` in `scripts/proof/`, is a program of the checks and no evidence. What stands in `target/` was made by a gate: broken copies of files that were asked, and the translator's Lean. A `lean` that somebody starts by hand is the real one and asks nothing.

### Lean behind walls [PROOF-GUARD-CONTAINED]

A list misses the next trick. So whatever Lean compiles in a gate, asked or not, it compiles behind walls that the system keeps (`scripts/proof/asked/contain.c`: Landlock and seccomp on Linux, `sandbox-exec` on macOS). Code that gets by the list:

- writes nowhere but in one new, empty folder. The repository, the guard, the answers and other modules are out of its reach;
- makes only the system calls that Lean needs, on Linux. All others are refused, so no list of harmful ones has to be complete. It starts no process, so nothing of it is left when Lean stops. Only then is the compiled module moved out of that folder;
- opens no socket, signals and traces no other process, and changes no date, mode, attribute or limit outside it;
- fails the run when it leaves anything but the module there.

If the system can't keep these rules, nothing is compiled. A `tool` that is run with `lean --run` has no walls. **Nobody has run the macOS walls yet**, and they don't refuse system calls by a list of allowed ones: count only on a run on Linux.

### The module is the file's [PROOF-GUARD-STATED]

Lean itself writes the module, so code that runs inside Lean can write another one and stop Lean. Such a module can be true in every line. A fresh check in the kernel, such as `lean4checker`'s, doesn't see anything wrong with it: it only isn't the file's.

So a second process, `Stated.lean`, reads the source and works out what it defines and states. It runs no proof: every theorem's proof is left out, and so is every tactic with a setting. Then it compares, before the module is put in place. The module is refused when

- a theorem states something else, or is missing;
- a definition, a type or an instance is different or missing. Two proofs of one statement inside a definition count as the same;
- it has something that the source doesn't have and Lean doesn't make by itself, or an axiom of its own;
- it imports something else.

The `lean` of the gates does this for every file but a `tool`, broken copies in `target/` included.

**What still gets through:** the comparison reads the module's declarations. What a module hands to later files beside them, such as which lemmas `simp` uses, which instance comes first or what a notation means, is not compared, so code that gets past the list and the walls could still change how a later file is read. That a statement is worth proving is up to the two signers, as ever.

## What a proof is really about [PROOF-GUARD-KIND]

**Every proof starts as explanatory. It counts only when [MutantKit](#every-proof-faces-mutantkit-proof-guard-mutantkit) passes it, from zero, and [two agents have signed it](#two-signatures-proof-guard-signed).** Nobody types in what a proof is: there is no word for it in `manifest.txt`, and a line that has one fails. A theorem is one of these:

- **Generated (correct by construction):** shipped code is generated from the definition that it is about, for every input, and it becomes false when that code is broken.
- **Real code:** it is about IR that the release really contains, for every input, and it becomes false when that IR is broken. Every function that the code calls is there too, not described.
- **Helper:** a theorem of one of the two types above stands on it.
- **Real code for chosen inputs only:** it runs the code on inputs that somebody picked. It is a test, and no score counts it.
- **Explanatory:** everything else, with the reason. A name, a comment or an import changes nothing.

Only the first three can be promoted. The file has to agree:

- A file in which no theorem is promoted opens with a note, the one for what the file is. A proof over a `source` file, whose code is generated, says `CONSTRUCTED, NOT YET PROVEN`. A proof about emitted IR says `IR PROOF, NOT COUNTED YET`. Every other file says `FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION`.
- In a file with a promoted theorem, `FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION` stands on every theorem that is not. No file with a note answers a line of `owed.txt`.
- A `source` file and a `tool` hold no theorem at all.

A theorem that is not promoted is handled by the [rules](#rules-proof-guard-rules). No score counts it, and no document may cite it as evidence.

A file listed as explanatory never runs in CI: the build fails when a make, shell or workflow file names it, or when it stands in a package that ships.

## Scores [PROOF-GUARD-SCORES]

🚨 **NOT MEASURED.** The tool that measured the scores is deleted, and nothing has taken over yet. `coverage-thresholds.json` keeps the last figures as floors that nobody may lower. They are no result of today. **Not measured is not 0%, and it is not the old figure either.**

- **COMPILER** (share of its code) and **C RUNTIME** (share of its functions) have two scores each, [constructed and proven](#constructed-and-proven-proof-guard-constructed).
- **IR** (share of the IR emitted for each [language feature](#language-features-proof-guard-features)) and **C RUNTIME, IR TO LEAN** (share of its functions) count what is proven on the emitted IR, for any input.
- **The total is everything,** handwritten and special-case IR included. Code without a proof is unproven.
- **Never add, average or mingle them.** A published figure names its score.
- **Every run starts from zero.** No stored pass, and no figure typed by hand.
- **A proof of one example program raises no score.** Neither do proofs for picked inputs, lines of Osprey packages, models and tests. Each has a count of its own.

### Every input [PROOF-GUARD-ANY-INPUT]

Only a theorem about every input can raise a score:

- Every argument is a variable of its own. No argument is a chosen value, and no variable stands twice.
- An integer argument ranges over `Int`, a flag over `Bool`.
- Nothing is assumed about them, except that a 64-bit argument is a 64-bit number (`IsInt`).
- The answer is one value, without "or", and is not a failed run.

A function without parameters has one input, so a theorem about that one run covers it.

### Language features [PROOF-GUARD-FEATURES]

The features come from the compiler's own definitions, so a new one counts as unproven from its first day: every expression, statement, pattern and `select` operation in `src/toolchain/schemas/ast.td` that emits code, each operator once for each type it takes, and every built-in function. [`ir-features.txt`](../../../scripts/proof/ir-features.txt) ties a feature to a function whose emitted IR is that feature and nothing else.

### Figures per project [COVERAGE-PER-PROJECT]

`coverage-thresholds.json` in the root holds one node for each project: its test coverage `threshold`, and its `formal_verification` figures or, with the reason, `formal_verification_exempt`. An emitted-IR program can never be exempt. `projects.scores` holds the scores, each in a node of its own. [`coverage.td`](../../../src/toolchain/schemas/coverage.td) declares the shape.

### Mutation score per project [MUTATION-SCORE]

🧬 **Every project in `coverage-thresholds.json` has a `mutation` entry. No exceptions.** It says how many of the breaks that [MutantKit](https://github.com/Nimblesite/mutantkit) makes in the project's code are caught.

- **Tests and proofs count together.** A break is caught when at least one test fails on it, or it makes what at least one proof states false. It counts once, so nothing is added up or averaged.
- **No answer is not caught.** A break that ran without a verdict stays in `breaks`. One that doesn't compile was never run, and isn't in `breaks`.
- **`score` is a floor:** the result of a real run, rounded down to one decimal. It may start low. It only goes up.
- **Not measured yet:** the entry is `not_measured`, with the reason. Never a guess, never 0.
- **One run of the tests.** The project's test script starts MutantKit, and MutantKit runs the tests. Its first run, on the unbroken code, is the project's test run in CI, with its failures and coverage. CI doesn't run the same tests on the same platform again.

CI fails on a project without an entry, a lower `score` and a `score` that turned into `not_measured`. A mutation score is no proof score: it says what the checks notice, not what is proven.

### The ratchet [PROOF-GUARD-RATCHET]

A score only goes up from PR to PR. `scripts/ci/verify-threshold-ratchet.mjs` compares the file with `main` and fails on a lowered test threshold, a lowered score, a lowered figure once it has reached 30, a lowered or missing [mutation score](#mutation-score-per-project-mutation-score), a proven name that is gone, and a project that drops a figure. **It compares two versions of a file and measures nothing.**

`unsigned_example_proofs` ([PROOF-GUARD-UNSIGNED-RECORD]) is what `main` recorded for 11 example programs before signatures existed: a percentage and 153 functions. Nobody signed the proofs behind it. It counts in no score, stays unchanged for explanatory value only, and is never to be shown as a score.

### Emitters and targets [PROOF-GUARD-EMITTER]

**Status:** specified, not built ([the targets plan](../../plans/targets/compile-targets-and-code-generation.md#target-model-and-emitters-target-plan)). Every emitter ([TARGET-EMIT](../compiler/Targets.md#emitter-contract-target-emit)) has its own IR score and its own floor.

- **The table drives it.** The emitters come from the target table ([TARGET-MODEL-TABLE](../compiler/Targets.md#target-description-target-model)), and none is named in a tool. An external or user emitter ([SOFT-IR-COMPILER](../compiler/SoftCodedIR.md#53-mode-1--compiler-level-soft-coded-target-specification-soft-ir-compiler)) is measured the same way, by its lifter `lift_T` and its `EmissionCertificate` receipts ([TARGET-EXTERNAL-PROOF](../compiler/Targets.md#targets-outside-this-repository-target-external), [SOFT-IR-CERT](../compiler/SoftCodedIR.md#75-the-emissioncertificate-schema-soft-ir-cert)).
- **One total lifter for each emitter** ([SOFT-IR-SEMANTICS-PKG](../compiler/SoftCodedIR.md#71-decentralized-semantic-contract-per-target-soft-ir-semantics-pkg)) says how large each function is and what it lifted, in the rows of [IR-LEAN-COVERAGE](IrToLean.md#what-was-translated-ir-lean-coverage) with one more field, the emitter.
- **`[PROOF-GUARD-EMITTER-COMPLETE]` Nothing emitted is left out.** Every unit in the emitter's map must appear in the lifter's rows and in the certificate's `unitReceipts` ([SOFT-IR-CERT-COMPLETE](../compiler/SoftCodedIR.md#75-the-emissioncertificate-schema-soft-ir-cert)). One that is missing is an error.
- **A proof counts for one emitter.** A proof about a function's LLVM IR says nothing about its WebAssembly or its GPU shader.
- **Verified hooks count, `--unsafe` ones never do.** A safe-mode hook ([SOFT-IR-HOOK](../compiler/SoftCodedIR.md#55-mode-2--scoped-lowering-hooks-with-full-semantic-context-soft-ir-hook)) that passes the gate and holds a kernel-checked `UnitReceipt` counts. Tier V4 hooks and unverified targets are unproven ([TARGET-HOOK-RECORD](../compiler/Targets.md#output-hooks-target-hook), [SOFT-IR-GATE-MANDATORY](../compiler/SoftCodedIR.md#74-mandatory-gate-policy-soft-ir-gate-mandatory)).
- **`[PROOF-GUARD-EMITTER-FLOOR]` One floor for each emitter.** The floor file has one scope for each shipped emitter: `ir` for LLVM, `wasm` for the direct emitter. An emitter without a scope is an error.
- **`[PROOF-GUARD-EMITTER-ENTRY]` A new emitter does not lower the bar.** It lands with a floor equal to its measured figure, at least the lowest floor of the emitters that already exist.

## Two signatures [PROOF-GUARD-SIGNED]

A theorem counts only when two agents have signed that it passes the three [rules](#rules-proof-guard-rules). Until then it is explanatory, which is no error. [`signatures.txt`](../../../scripts/proof/proof-guard/signatures.txt) has one line for each theorem and signer:

`proof file#theorem | function | signer | proof hash | code hash | break | input | lazy: break input | given: assumption = what makes it true, ... | proves: ... | valid: ...`

- **Signer:** the id of the session that signs. The commit that adds the line has the same id. No session that wrote on the proof file or on the code may sign.
- **Hashes:** what was signed: what the theorem says, and every shipped definition it speaks of, both as Lean holds them. The signature is void once either changes. For compiled code they are the hashes of the two whole files.
- **Break:** a patch in `signed-breaks/` that changes the shipped code and nothing else. The broken code has to compile. All patches for one theorem make different code, and at least one `break` changes the answer for an ordinary input: no 0, 1, -1, power of two or end of a type.
- **Input:** the arguments for which the break changes the answer, such as `23456 7`. Where the claim is about calls one after the other, it lays out every input of the claim in order: a number for each field, a flag as 1 or 0, a choice as the number of its constructor from zero, and a list as its length and then its items.
- **Lazy:** a second patch and input: wrong code that stays inside every limit, such as a capacity that is always the largest one.
- **Given:** each [assumption](#assumptions-proof-guard-assumes) and what makes it true, `fits = src/a.c#check`, or `none`. The signer has read that check in the shipped code.
- **Proves and valid ([PROOF-GUARD-COMMENT]):** the signer's comment, in their own words. `proves:` says what holds for the shipped code. `valid:` says why: what links it to the code, which break falsifies it, which junk code it catches, and what backs each assumption. A signature without them, or in the words of the other signer, is void.

**Every run applies both signers' breaks again.** The function has to give another answer for the input, and the theorem has to be false on the broken code. A proof that merely stops compiling shows nothing, because a harmless change does that too. **No run does this yet:** it needs MutantKit's job.

**Likely mirrors ([PROOF-GUARD-RESTATES]):** a theorem that closes by nothing but putting the code in place of its name probably only repeats it. It counts only when both signatures end with `| adds: <what the theorem says that the code does not>`.

**Refused:** a line `# refused: <namespace>: <theorem>, <theorem>: <why>` in the same file takes a theorem out for good, whoever signs it. An auditor writes one for a theorem that breaks the third [rule](#rules-proof-guard-rules). Every break of the code makes a mirror false, so no break can find it. `tree_add_iff` was one: the code says `(groupInSet || parentInSet) && !isSelf && !alreadyInSet`, and the theorem said that it is true exactly when those same conditions hold. A function whose only theorem is refused is unproven.

**A session id in a commit is only a claim.** It stops careless and stale signatures, not somebody who sets out to lie. The breaks carry the weight.

### Authors and squash merges [PROOF-GUARD-AUTHORS]

Every pull request is squashed, so none of its commits is on `main` afterwards. What has to last is in two files on `main`: `signatures.txt`, and [`authors.txt`](../../../scripts/proof/proof-guard/authors.txt) with every session that wrote on a proof file or on the code it is about. Whoever changes one of those files adds their session there, and never takes one away. `unknown` stands for a file that no commit named a session for, and it stays: nobody can show then that a signer didn't write it, so no signature about it counts.

The message of a squash merge is the text of the pull request, so a session that the text names is an author of every file in it. Whoever opens a pull request that changes a proof or its code can't sign for it.

**Nothing in CI checks either file yet.** MutantKit's job has to: a line that `main` doesn't have was brought by a commit of its signer, every session with a commit on a proof or its code is in `authors.txt`, and nobody whom `main` had there is gone. After the squash those commits can't be seen any more, so it has to be checked while the pull request is open.

### Assumptions [PROOF-GUARD-ASSUMES]

A theorem that assumes what the shipped code is not shown to check scores zero, however many have signed it. The author names what makes an assumption true in the comment above the theorem, on a line `Given <assumption>: <theorem>` or `Given <assumption>: <path>#<function>`. An assumption fails the theorem when it names:

- nothing
- a function that the file does not define, or that is in a test or anything else that does not ship
- a theorem that is not about shipped code, that stands on this one, or whose own assumptions fail
- a rule that no shipped code calls

One inside the claim is an assumption too, such as `n < 9 → …` below an `∃` or an `↔`. The `given:` field of a signature has to say the same as the `Given` line. Whether the named check really makes the assumption true is for the signers to judge.

**Inputs left out ([PROOF-GUARD-HOLES]):** `(n < 9 ∧ f n = n + 1) ↔ n < 9` and `f (min n 9) = min n 9 + 1` hold for every `n` and say nothing about 10. Such a theorem has a hole, and what can't be decided counts as one.

### Which build a proof is about [PROOF-GUARD-RELEASE]

[`compiled-proofs.txt`](../../../scripts/proof/compiled-proofs.txt) says for each proof about compiled code which object or program is compiled, and which functions of it are translated. For C, that is the release build's own command and this machine's clang. The Linux and Windows release builds use that clang too (`OSPREY_RUNTIME_CC`, set by [`install-tools.sh`](../../../scripts/ci/install-tools.sh)); the Windows archives are built on Linux by `make _runtime_windows`. The macOS build uses Apple's clang, so a theorem about this IR is not yet one about those files. Which compiler built the published archives is in [`release-builds.txt`](../../../scripts/proof/release-builds.txt).

## The library under the proofs [PROOF-GUARD-LEMMAS]

The proofs of emitted code run on shared rules: how LLVM's instructions, memory and the runtime calls behave ([IR to Lean](IrToLean.md)). Theorems about those rules alone prove nothing about the compiler, so they are listed as `lemmas` and no document may cite them as a proof.

**Nothing checks any more whether a proof needs each library theorem.** MutantKit has to report the ones that no proof of shipped code stands on.

That the rules themselves are right is a different question. A `replays` model answers it, by comparing them with LLVM ([IR-LEAN-DIFFERENTIAL](IrToLean.md)).

## Claims in documents [PROOF-GUARD-CLAIMS]

A line that says proved, theorem, formally verified, machine-checked or the like names the proof file behind it, by a path that fits one file only. The guard reads Markdown, HTML and the other text files of the site. A line that is no claim is explained in `allow.txt`:

- `path | words from the line | reason` explains those words on that one line, and nothing else on it.
- `path | N lines | reason` is for a document whose subject is proofs, such as this one. The file then holds exactly N such lines, so the next line somebody adds has to be read.

An entry that matches nothing fails, and so does a pattern that would explain lines nobody has read. A claim that names an `unfinished`, explanatory or `condemned` file fails, whatever else it names.

**Noted files ([PROOF-GUARD-NOTED]):** no list of claim words is complete, so a document or a Rust doc comment may name a file with a [note](#what-a-proof-is-really-about-proof-guard-kind), with or without `.lean`, only on a line that says it does not count: `not counted yet`, `does not count`, `counts for nothing` or the note's own words. A second file on the line excuses nothing, and `allow.txt` excuses nothing here.

## Missing proofs [PROOF-GUARD-MISSING]

Deleting a fake leaves a hole where people thought there was a proof. [`owed.txt`](../../../scripts/proof/proof-guard/owed.txt) names what shipped code has to keep, `name | shipped file | what it has to keep`, and [`evidence.txt`](../../../scripts/proof/proof-guard/evidence.txt) holds the answers. The build fails while a line has none:

- `proof-guard.sh --missing` prints the lines without an answer and fails while there is one. CI runs it in a job of its own, `Missing proofs`, and the required check waits for that job. So the build is red for one reason that anybody can read, and every other job still says whether the code works.
- The guard itself fails when a line names a file that is not there or does not say what to keep, and when no workflow runs `--missing`.
- A line never leaves `owed.txt`. It gets an answer. Deleting it, or rewriting it to ask for less, brings the fake back.

A proof is the best answer. Where no straightforward proof about the shipped code can be written yet, a test can answer.

## Tests that stand in for proofs [PROOF-GUARD-TESTED]

A check that runs a model beside real code is a test, never a score. Keep it only if it runs on what the compiler really does and catches a bug ordinary tests miss.

A test shows many cases, not every case, so its line is counted as tested and never as proved. It counts at all because it is known to fail when the code is wrong:

- `name | proved | proof file` answers a line with a proof that the manifest ties to shipped code.
- `name | tested | runner | test | break` answers it with one named test and a patch in [`breaks/`](../../../scripts/proof/proof-guard/breaks) that spoils the shipped code. The runner is `cargo PACKAGE lib` or `cargo PACKAGE TARGET`, `c SUITE`, or `osprey FILE`.
- `proof-guard-tested.sh --run GROUP` runs the test, applies the break, and wants that very test to fail by its name. A break that does not compile, or that crashes before the assertion, shows nothing and fails the job.
- A break changes shipped code only, never a test, and for each line at least one break changes the file that the line is about.
- When the shipped code changes and a break no longer applies, the guard fails until somebody writes the break again.

## Explanatory files [PROOF-GUARD-EXPLAINS]

A Lean file that generates no code stays only as the exception in the [rules](#rules-proof-guard-rules). It also meets six conditions. The build fails when one is broken, but it doesn't follow imports, so those are for MutantKit and the reader:

- Its first ten lines say `FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION`.
- Its first twenty lines say `Why not yet:` and then why the code cannot be generated from it, or its emitted IR proved.
- It depends on [nothing that ships](#what-a-proof-is-really-about-proof-guard-kind).
- The document that shows it says the same.
- No make, shell, script or workflow file names it, so CI never runs it.
- No claim cites it, no proof imports it, and it answers no line of `owed.txt`.

## The WEAK mark [PROOF-GUARD-WEAK]

A comment that starts with `-- WEAK:` marks a claim in a Lean file that asserts too little, and says why:

- **`stays true when ...`**: Lean accepts the same statement about a broken copy of the code. The comment names the break.
- **`it only repeats the code`**: the claim says again what the code says, so it can't show that the code is wrong.
- **`it only checks picked inputs`**: the code can be wrong for every other input and the claim still holds.

**The number of marks is a minimum.** Two claims about picked lists had no mark until MutantKit changed `>` to `>=` in the source and neither noticed. More may be missing.

A weak claim is never signed. If a signed one turns out to be weak, its signatures go. **No mark doesn't mean strong**: only obvious breaks were tried (a function that always answers the same, hands back an input or is wrong for every input), and the compiled code of loops, lists, deadlines with GC and the memory runtime had none that could be tried.

## Waiting files [PROOF-GUARD-WAITING]

A definition that shipped code can still be generated from, but isn't yet, waits in `src/toolchain/benchmarks/proof/waiting/`. Nothing there can count, not even with signatures: the build fails when the manifest lists one, and no score may read the folder.

Each file opens with the explanatory note and says `Would generate: <path>#<function>`. When its code is generated, it moves out.

## Condemned files [PROOF-GUARD-CONDEMNED]

A file that should go but still waits for a decision is listed with a date. Every run prints it. After the date the build fails until the file is deleted.

## Adding a proof [PROOF-GUARD-ADD]

1. State the theorem about the shipped code: the emitted module, or the Lean file a package is built from.
2. Build and check it in a gate script, and let the gate refuse broken versions of the code.
3. Add its line to `manifest.txt`, with the make target that runs the gate as its runner.
4. Name that make target in a workflow, so that CI runs it.
5. When it answers a line of `owed.txt`, add `name | proved | proof file` to `evidence.txt`.
6. Run `make _ci-contracts` for the list and the documents, and the make target for the theorems. Then run MutantKit on the file.

A model needs a comparison before it needs a theorem. Print its answers, compare them with the real thing in CI, and plant a mistake in the model to see the comparison fail.

## What the guard cannot see [PROOF-GUARD-LIMITS]

**A green build says nothing about whether a proof is real.** The guard reads lists and documents. What a tool can find out about a proof is MutantKit's job, and the two signers decide.

- **A tactic of the shared library.** A file that runs code [while Lean compiles it](#a-file-that-runs-code-while-lean-compiles-it-proof-guard-compiles) is refused, but a lemma file may write a tactic with `elab`, and Lean runs that tactic for each proof that uses it, [behind walls](#lean-behind-walls-proof-guard-contained). Nothing checks what else it does: a reader has to. The same holds for a `tool`.
- **Whether a comparison is a good one.** For `replays` it checks that a script runs the model or that a test reads its table. How many cases are compared, and whether a wrong model fails, is up to the script. The scripts in this repository plant mistakes to show that.
- **Whether the statement is the one that matters**, and whether its words match the sentence in a document.
- **Mistakes in what is trusted.** A wrong rule in the generator, in the IR translator or in the meaning given to an instruction makes a proof look tied to code that behaves differently.
- **What a `fixture` or `tool` line hides.** A proof listed there by mistake is found only by reading the list. No document may cite one.
- **Claims in pictures, films and code comments.**

## Tests [PROOF-GUARD-TESTS]

`make _test_proof_guard` plants fakes and expects each one to be refused for its own reason: `proof-guard.test.sh` in a small repository, for the list and the documents, and `audit.test.sh` in a small repository that ships generated code, for the files that run code and the modules that aren't their file's. Honest files beside each group have to pass. Fake proofs are [MutantKit's own tests](https://github.com/Nimblesite/mutantkit/tree/main/tests/crusher).
