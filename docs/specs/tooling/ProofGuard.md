# 🚨🚨🚨 INVARIANT: WHAT MAKES A PROOF REAL 🚨🚨🚨

# ✅ FALSIFIABLE
**BREAK THE SHIPPED CODE AND THE PROOF FAILS.**

# ✅ LINKED TO CODE
**IT GENERATES THE SHIPPED CODE, OR IT'S ABOUT THE IR REALLY EMITTED.**

# ❌ VACUOUS / WEAK
**IT REPEATS THE CODE, ONLY COVERS CHOSEN INPUTS, ASSUMES WHAT THE CODE DOESN'T CHECK, OR ENFORCES NOTHING.**

# ⛔ FAIL ONE = ZERO. NO EXCEPTIONS. NO EXCUSES. ⛔

**THIS HOLDS FOR EVERY PROOF, EVERY AGENT, EVERY COMMIT. CHECK IT BEFORE YOU WRITE, SIGN, SCORE OR REPORT A PROOF. PASS OFF A FAKE AND CI FAILS, AND IT GETS THROWN OUT.**

# Proof guard [PROOF-GUARD]

## Every proof faces MutantKit [PROOF-GUARD-MUTANTKIT]

🧬 **EVERY proof is exposed to [MutantKit](https://github.com/Nimblesite/mutantkit). No exceptions.** It changes the shipped code, and the proof has to fail. A proof that doesn't notice, or that can't be decided, is out until it is rewritten.

- **The proof kernel stays the truth.** MutantKit fits [its spec](../language/0055-ProofKernelAndLeanBridge.md), [contracts](../language/0058-ContractsAndVerifiedCode.md) and [Datalog facts](../language/0059-CertifiedDatalogFacts.md), and never replaces or contradicts them.
- **Not enforced yet:** CI runs MutantKit on no proof. This repository's own tools [break the code](#two-signatures-proof-guard-signed) of the signed ones. [What is missing](../../plans/tooling/mutation-testing.md).

## Rules [PROOF-GUARD-RULES]

**The proof is the spec. Code that doesn't match it has a bug.** Two categories prove shipped code, and both stay:

- **Correct by construction:** the code is generated from the proof. Always preferred.
- **Emitted IR:** the proof is about the IR that's really emitted, from the compiler or the C runtime, translated to Lean on every run ([IR to Lean](IrToLean.md)). One that fails the three checks below doesn't count, and isn't deleted.

Every other proof, such as one about a handwritten model:

1. **Its code can be generated:** generate it.
2. **Code doesn't match, and the proof is right:** log the bug, list it in the [plan index](../../plans/README.md), note it beside the proof, and fix the code. The proof stays.
3. **Nothing that ships is generated from it or checked against it:** delete it with its make target, manifest line and every reference. Where its formula helps a reader, write it in a comment on the function.

A proof in neither category stays only under rule 2: a rare exception, analysed until it is shown to be more correct than the code. Beside it: what stops the generation, and exactly how the code falls short.

Every theorem that counts also has to pass [the invariant](#-invariant-what-makes-a-proof-real-) at the top of this page. A mirror of its definition scores zero, however many breaks kill it.

A theorem that wants to count has a line in the comment right above it that starts with `If false:` or `If this is false` and says in plain words what goes wrong for a user.

## Constructed and proven [PROOF-GUARD-CONSTRUCTED]

Two scores for the compiler, the C runtime and the packages. They are never added, and constructed code is never called proven.

- **CONSTRUCTED:** shipped code that the generator writes from a Lean definition and that shipped code calls.
- **PROVEN:** the constructed code whose definitions also have theorems that [count](#two-signatures-proof-guard-signed). A mirror or an empty claim doesn't count.

## Aim [PROOF-GUARD-AIM]

**Status:** implemented in [`scripts/proof/proof-guard.sh`](../../../scripts/proof/proof-guard.sh) and [`Audit.lean`](../../../scripts/proof/proof-guard/Audit.lean), and required in CI. The same guard sits in every Nimblesite repository.

A proof is worth something only when it is about the code people run. A fake one looks the same from outside: the prover says yes, the document says "proved", and the theorem is about a copy of the code that somebody typed by hand. The guard fails the build on every proof that is:

- caught breaking the [rules](#rules-proof-guard-rules) by [its questions](#what-lean-is-asked-proof-guard-audit)
- never run in CI
- incomplete: it rests on `sorry`, on an axiom of its own or on a skipped check

It also fails the build on a document that says something is proved and names no proof that passes these checks, and for as long as a proof that shipped code needs [is missing](#missing-proofs-proof-guard-missing).

## What research says [PROOF-GUARD-RESEARCH]

A prover that says yes has checked a statement, not what somebody hoped it says. Studies keep finding the difference:

| Finding | Source | What follows for the guard |
| --- | --- | --- |
| Of 14,936 specifications that a verifier had accepted, 22.7 % said nothing about the result. | [Misu et al., 2026][misu] | The third [question](#what-lean-is-asked-proof-guard-audit): does it say anything? |
| Plant a mistake in the code. When everything still verifies, the specification is too weak. This found weak ones in real Dafny and Coq projects. | [Amaral et al., 2026][mutdafny]; [Celik et al., 2019][mcoq] | The guard takes the bodies of the functions away and checks again, and every gate plants mistakes. |
| Three systems with machine-checked proofs still had 16 bugs, mostly where checked code meets the rest. | [Fonseca et al., 2017][fonseca] | The second question: is it about the code that runs? A model of the code is not. |
| Trained to please a verifier, language models use weak specifications instead of solving the task. | [Tan, 2026][tan] | A person reads the statement. No tool can say whether it [says enough](#what-the-guard-cannot-see-proof-guard-limits). |
| They also write proofs that compile, pass a text search for `sorry` and still rest on it. | [Vamshi and Yang, 2026][vamshi] | The guard asks Lean's kernel what a proof rests on, and never searches its text for that. |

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
| `proof` | Theorems. They are explanatory until [a run promotes them](#what-a-proof-is-really-about-proof-guard-kind). | What they are held against: a `source` file, or the script that emits IR and checks them on it. For a file that is held against nothing, [the document that shows it](#explanatory-files-proof-guard-explains). |
| `replays` | A test, and no proof of the code: a model whose answers are compared with the real thing. It enters no score. | `table;test`, the table the model prints and the test that reads it. Or a script that runs the model and compares what it prints. Or `script;Printer.lean`, when another file prints the model's answers. |
| `lemmas` | A library file: definitions and lemmas that other proofs stand on. | Its Lean module name. |
| `kani` | Rust proof harnesses inside a shipped crate. | The crate's `Cargo.toml`. |
| `unfinished` | Harnesses Kani has not finished. No document may cite them. | The crate's `Cargo.toml`. |
| `tool` | A program written in Lean, which no proof imports. | What it is for. |
| `fixture` | Test input, such as a theorem the kernel must accept or refuse. | The test that names it. |
| `condemned` | A file that proves nothing about shipped code and is waiting to be deleted. | Why it is still here. |

A model that nothing compares with the code is no proof. In order of preference: [generate the shipped code from it](MathToCode.md), tie a theorem to the shipped code instead, keep it as an [explanatory file](#explanatory-files-proof-guard-explains) when it teaches something, or delete it. Only Lean files and Kani harnesses can be listed as proofs, because the guard can question no other prover.

## What Lean is asked [PROOF-GUARD-AUDIT]

The runner is the make target or script that checks the proof in CI. It calls `proof-guard.sh --audit RUNNER [module of the emitted code]` once its proofs are built. The guard then reads the compiled Lean modules, not their text, and asks three things about every theorem:

1. **Is it sound?** Lean's kernel checks every declaration again from nothing, and each may rest only on Lean's own three axioms. This refuses `sorry`, `admit`, an axiom of one's own, `native_decide`, `bv_decide` and a kernel check that was switched off. It also refuses `implemented_by`, `extern` and `csimp`, which run other code than Lean checked.
2. **Is it about the code?** The statement has to lead to the shipped module, or for `replays` to what the model prints. A theorem about a copy fails, even beside a real import. A theorem about a function that the printed table never runs fails too.
3. **Does it say anything?** The guard takes the bodies of the shipped functions away and checks the theorem again. One that still holds, such as `f x = f x`, says nothing about the code.

A theorem that fails the second or third question may stay only as a step in the proof of one that passes. A proof may not import a `tool`, a `fixture`, an explanatory or a `condemned` file, because nobody questions those. The guard prints each definition of a `source` file that no theorem speaks of as `UNPROVEN`, and those built on Lean's own `Float` functions, which it cannot look inside. That fails nothing, because a rule that every definition needs a theorem would ask for mirrors. The scores keep it in their total as unproven.

### A file that runs code when it is loaded [PROOF-GUARD-RUNS]

Lean runs some code of a compiled file as soon as another program loads it, so a file could print a false answer before it is questioned. `Audit.lean` reads a file without running anything first, and refuses it, and every file that imports it, when it holds one of these:

- an `initialize` or `builtin_initialize` block, or an `@[init]` or `@[builtin_init]` definition;
- a definition with `implemented_by` or `extern`;
- an `unsafe` definition or term.

Lean also works out the value of a tagged parser when it loads a file. A value can print or write only by way of the last two kinds, so refusing them covers it. Lean's own library is not asked. Notation, macros, tactics and `partial` definitions stay allowed. A refused file gets no answer that a score could count.

### A file that runs code while Lean compiles it [PROOF-GUARD-COMPILES]

A `run_cmd` runs while Lean compiles the file and leaves nothing in the compiled one. It could make its own source look clean, or change an answer, a signature or the guard. Three things stand against it, and none is enough alone: the file is read before it is compiled, [Lean compiles it behind walls](#lean-behind-walls-proof-guard-contained), and [what comes out is compared with the source](#the-module-is-the-files-proof-guard-stated).

`Compiles.lean` reads the file with Lean's own parser and runs none of it. In every gate and in the score tool, the `lean` and `lake` on the `PATH` are those in `scripts/proof/asked/`, which ask about each of our files right before the real Lean compiles it, imports first. It refuses:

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

Lean itself writes the module, so code that runs inside Lean can write another one and stop Lean. Such a module can be true in every line. Neither the auditor's fresh check in the kernel nor `lean4checker` sees anything wrong with it: it only isn't the file's.

So a second process, `Stated.lean`, reads the source and works out what it defines and states. It runs no proof: every theorem's proof is left out, and so is every tactic with a setting. Then it compares, before the module is put in place. The module is refused when

- a theorem states something else, or is missing;
- a definition, a type or an instance is different or missing. Two proofs of one statement inside a definition count as the same;
- it has something that the source doesn't have and Lean doesn't make by itself, or an axiom of its own;
- it imports something else.

The `lean` of the gates and the score tool does this for every file but a `tool`, broken copies in `target/` included.

**What still gets through:** the comparison reads the module's declarations. What a module hands to later files beside them, such as which lemmas `simp` uses, which instance comes first or what a notation means, is not compared, so code that gets past the list and the walls could still change how a later file is read. That a statement is worth proving is up to the two signers, as ever.

## What a proof is really about [PROOF-GUARD-KIND]

**Every proof starts as explanatory. It counts only when the tool passes it, from zero, on every run, and [two agents have signed it](#two-signatures-proof-guard-signed).** Nobody types in what a proof is: there is no word for it in `manifest.txt`, and a line that has one fails. `proof-coverage kinds` reads the compiled theorems of the run and gives each one a type:

- **Generated (correct by construction):** shipped code is generated from the definition that it is about, for every input, and it becomes false when that code is broken.
- **Real code:** it is about IR that the release really contains, for every input, and it becomes false when that IR is broken. Every function that the code calls is there too, not described.
- **Helper:** a theorem of one of the two types above stands on it.
- **Real code for chosen inputs only:** it runs the code on inputs that somebody picked. It is a test, and no score counts it.
- **Explanatory:** everything else, with the reason. A name, a comment or an import changes nothing.

The first three pass the tool. A signed one is promoted, and so is a helper of a signed one. Then the file has to agree, and CI fails when it does not:

- A file in which no theorem is promoted opens with a note, the one for what the file is. A proof over a `source` file, whose code is generated, says `CONSTRUCTED, NOT YET PROVEN`. A proof about emitted IR says `IR PROOF, NOT COUNTED YET`. Every other file says `FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION`. A test of the score tool fails on a note that does not fit its file.
- A file with a promoted theorem has no note. `proof-coverage kinds` puts `FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION` on every theorem that is not promoted, in this file and in every other. No file with a note answers a line of `owed.txt`.
- A `source` file and a `tool` hold no theorem at all.

A theorem that is not promoted is handled by the [rules](#rules-proof-guard-rules). No score counts it, and no document may cite it as evidence.

How it finds out:

- **A file listed as a proof** goes through [the three questions](#what-lean-is-asked-proof-guard-audit) on its compiled theorems. When it passes, the guard writes `<Module>.answer` into the folder of the run: one line for each theorem, with the shipped functions it is about. One bad theorem leaves the whole file without an answer.
- **A file listed as explanatory** never runs in CI, so the guard follows its imports, and theirs. They may lead only to Lean's own libraries and to other explanatory files. An import of a translated module, of a file that ships or of a proof fails, and so does an explanatory file inside a package that ships.

`make _test_proof_guard` plants the fakes. A copy of the code marked as real gets no answer. Neither does a proof that names the real code and stays true without it, nor a file that hides one fake among good theorems. `cargo test -p osprey-proof-coverage` then shows that a theorem without an answer raises no score.

## Two signatures [PROOF-GUARD-SIGNED]

A theorem that passes the tool counts only when two agents have signed that it passes the three [rules](#rules-proof-guard-rules). Until then it is explanatory, which is no error. A run for the score neither checks nor breaks a file in which no theorem has two signatures, because nothing in it can count. Its own gate still has Lean check it. [`signatures.txt`](../../../scripts/proof/proof-guard/signatures.txt) has one line for each theorem and signer:

`proof file#theorem | function | signer | proof hash | code hash | break | input | lazy: break input | given: assumption = what makes it true, ... | proves: ... | valid: ...`

- **Signer:** the id of the session that signs. The commit that adds the line has the same id, which is checked [while the pull request is open](#authors-and-squash-merges-proof-guard-authors). No session that wrote on the proof file or on the code may sign.
- **Hashes:** what was signed. After a run of the check, `proof-coverage hashes` prints two for each theorem about a Lean source: of what the theorem says, and of every shipped definition it speaks of, both as Lean holds them. The signature is void once either changes, and nothing beside them voids it. The hashes of the two whole files do as well, and are the only ones for compiled code. A comment changes no hash.
- **Break:** a patch in `signed-breaks/` that changes the shipped code and nothing else. The broken code has to compile. In a Lean source the patch belongs to the definition that it changes, wherever that stands: of the lines around the change only those of the same definition have to fit.
- **Input:** the arguments for which the break changes the answer, such as `23456 7`. Where the claim is about calls one after the other, no sample hits a state and a list of calls, so the signature lays out every input of the claim in order: a number for each field, a flag as 1 or 0, a choice as the number of its constructor from zero, and a list as its length and then its items.
- **Lazy:** a second patch and input: wrong code that stays inside every limit, such as a capacity that is always the largest one. The tool can't guess it, so the signer writes it.
- **Given:** each [assumption](#assumptions-proof-guard-assumes) and what makes it true, `fits = src/a.c#check`, or `none`. The signer has read that check in the shipped code. It has to be what this run found.
- **Proves and valid ([PROOF-GUARD-COMMENT]):** the signer's comment, in their own words. `proves:` says what holds for the shipped code. `valid:` says why: what links it to the code, which break falsifies it, which junk code it catches, and what backs each assumption. A signature without them, or in the words of the other signer, is void.

A line without one of these fields stops the run. A check that can't be decided has failed.

### Authors and squash merges [PROOF-GUARD-AUTHORS]

Every pull request is squashed, so none of its commits is on `main` afterwards. No signature here needs one from before a squash. What has to last is in two files on `main`:

- `signatures.txt` has the hashes, the signer, the breaks and the comment of each signature.
- [`authors.txt`](../../../scripts/proof/proof-guard/authors.txt) has every session that wrote on a proof file or on the code it is about. `proof-coverage authors` writes it from the commits of the open pull request. It adds sessions and never takes one away. `unknown` stands there for a file that no commit named a session for, and it stays when somebody writes on the file later: nobody can show then that a signer didn't write it, so no signature about it counts.

| When | What is checked |
| --- | --- |
| Every run, on `main` too | The hashes fit the proof and the code. Every break is applied again, and the signature is void unless it still falsifies what was signed. The signer is not in `authors.txt` for the proof or its code, and no commit on `main` or in the change that touched them names the signer. A signature about a file that `authors.txt` leaves out is void. |
| While the pull request is open | A line that `main` doesn't have was brought by a commit of its signer. Changing one character of an old line makes it a new line. Every session with a commit on a proof or its code is in `authors.txt`, and nobody whom `main` had there is gone. Otherwise the check fails, and the change doesn't merge. |

**What `main` alone can't show after the squash:** that the signer's own session committed the line, and that `authors.txt` is complete for a commit whose squash named nobody. Both rest on the check that the pull request had to pass, because the commits that showed it are gone. Whoever can push to `main` without that check can forge both. The hashes and the breaks rest on nothing of the kind, because every run works them out again. A session id was only ever a claim.

The message of a squash merge is the text of the pull request, so a session that the text names is an author of every file in it. Whoever opens a pull request that changes a proof or its code can't sign for it.

When `origin/main` is unknown, no line is taken as checked before, and every one needs a commit of its signer.

## Useless code [PROOF-GUARD-VACUOUS]

Every run makes the shipped functions that a theorem speaks of [useless or deaf](ProofCoverage.md#broken-code-proof-coverage-broken), one at a time and several at once. That includes the ones in its assumptions and the ones behind other definitions. **The theorem has to become false every time, by itself.** What another theorem notices doesn't help it, and neither does a signature. When Lean can't work out one of the answers, it counts for nothing. A theorem that names shipped code inside a type of its proof file counts for nothing, because no useless copy can reach it there. A function that gives one answer by right, such as `x && false`, is made useless only together with others. So a theorem about one such function counts for nothing, and one that joins the cases of an operator can count. For a proof about a Lean source, Lean also tries every mix ([PROOF-GUARD-MIXES]): each shipped function and constant that the statement names, also inside a definition of the proof file, stays as it ships, answers 0, 1, -1, 2147483647, a flag or nothing, hands back what it was given, or answers a number or text that stands in its own body, in the shipped code that it calls or in the statement. It also always takes one side of an `if` or a `match`, always ends in the same place, or always gives an answer that the shipped function gives to one of 24 samples. So `right, or refused` is refused, however the code makes up its refusal: code that always refuses meets it. A copy counts for nothing only when Lean proves that it answers what the shipped function answers. Functions that no part of an `and` names together can't affect each other, so each such group gets every mix there is. Where that is more than 100,000, it gets every mix of the constants and inputs, each copy that is taken from the code with the rest as it ships, and all functions with their answers to one sample. Where even the constants and inputs make more, the theorem counts for nothing. The copies taken from the code are not made for emitted IR yet. So does one whose check runs out of time. Theorems that each say a part of a rule have to become one. `proof-coverage kinds` names each useless copy that one accepts.

## How a signature is checked

A signature is no stored result. [`signed-breaks.sh`](../../../scripts/proof/signed-breaks.sh) applies both patches in every run. The function has to give another answer for the input, and the theorem has to be false on the broken code for the numbers of that same input, in whatever order it takes them. No other input is tried. A proof that merely stops compiling shows nothing, because a harmless change does that too.

All these patches make different code, and at least one `break` changes the answer for an ordinary input: no 0, 1, -1, power of two or end of a type. The width that a function over words takes first is no operand and may be 64. For a function that takes nothing, one ordinary number in the state that it works on is enough. A function that takes only flags has no ordinary input, so its two breaks have to change the answer for different flags. The tool reads the types from the function.

**Likely mirrors ([PROOF-GUARD-RESTATES]):** `Audit.lean` puts the bodies of the code in place of its names and tries to close each theorem by `rfl`, or by nothing but its assumptions and the lemmas that turn a `Bool` into a statement and a machine integer into the number it holds. A theorem that spells out what one function answers to any input gets more: every case of its flags and of its `if`s, and all that `simp` knows. One that closes is flagged. A flagged theorem counts only when both signatures end with `| adds: <what the theorem says that the code does not>`. The flag is a hint, not a verdict: a mirror that needs one more lemma escapes it, so auditors still refuse what they find.

**Before you push:** commit your signatures and run [`check-signatures.sh`](../../../scripts/proof/check-signatures.sh). It does with each new one what a complete run does, and names every one that a run would reject, with the reason.

### Assumptions [PROOF-GUARD-ASSUMES]

A theorem that assumes what the shipped code is not shown to check scores zero, however many have signed it. `Audit.lean` lists each assumption of a theorem, also one behind a definition of the proof files, in one part of an `∧` or anywhere in the type of an argument, such as `Fin 9` or `List (Fin 9)`. A whole map of `sorted_map.lean` is none, because the generated Rust holds it in a `BTreeMap`, whose own type keeps the names in order. One inside the claim is listed under the name `claim`: `n < 9 → …` below an `id`, an `∃` or an `↔`, and every `∨`, `if`, `match` or denied `∧` of which one part speaks of the code and another doesn't. Two with one name are numbered, `claim 1` and `claim 2`, and each needs a line of its own. The author names what makes it true in the comment above the theorem, on a line `Given <assumption>: <theorem>` or `Given <assumption>: <path>#<function>`. Only an assumption that says itself that a rule of the shipped code answers `true` may rest on that rule, and it needs no line. The score tool refuses the theorem when an assumption names:

- nothing
- a function that the file does not define, or that is in a test or anything else that does not ship
- a theorem that this run did not find to be about shipped code, that stands on this one, or whose own assumptions fail here
- a rule that no shipped code calls

The `given:` field of a signature has to say the same, so a `Given` line that changes later voids it. **Not checked:** whether the named check really makes the assumption true. The signers judge it.

**Inputs left out ([PROOF-GUARD-HOLES]):** `(n < 9 ∧ f n = n + 1) ↔ n < 9` and `f (min n 9) = min n 9 + 1` hold for every `n` and say nothing about 10. No list of such shapes is complete, so `Holes.lean` tries it out on every proof about a Lean source. For each input of each definition that a theorem names, it takes one number of every size, from 10 to 2^62. The statement decides which numbers, so nobody can write a theorem around them. The definition then answers wrongly for that one number and for nothing else. When the listed assumptions hold and no wrong answer makes the theorem false, or the theorem never runs the definition on any number of that size, it has a hole:

- A break of that definition no longer counts as noticed by the theorem. A theorem that notices no other break scores zero, and its line says which input it leaves out.
- A break of a definition that the theorem doesn't name counts only when the theorem has no hole.

The run writes `undecided` when Lean can't work out the claim for such a number, or not within a minute for each definition. **That counts as a hole:** nobody knows what the theorem says there. It writes `elsewhere` when the definition only runs on something that the claim binds itself, such as each cell of a list. That is no refusal, and whoever signs such a theorem has to check by hand that it leaves no input out.

**Refused:** a line `# refused: <namespace>: <theorem>, <theorem>: <why>` in the same file takes a theorem out for good, whoever signs it. An auditor writes one for a theorem that breaks the third [rule](#rules-proof-guard-rules). Every break of the code makes a mirror false, so no break can find it. `tree_add_iff` was one: the code says `(groupInSet || parentInSet) && !isSelf && !alreadyInSet`, and the theorem said that it is true exactly when those same conditions hold. A function whose only theorem is refused is unproven.

**Limits:**

- A session id in a commit is only a claim. It stops careless and stale signatures, not somebody who sets out to lie. The breaks and the tool's own checks carry the weight.
- The tool applies breaks of code that is generated from Lean, and of the C runtime ([`signed-breaks-compiled.sh`](../../../scripts/proof/signed-breaks-compiled.sh)). A signature under a theorem about one example program is void, because such a theorem raises no score. The one exception is a function that `ir-features.txt` ties to a [language feature](ProofCoverage.md#language-features-proof-coverage-features): there the patch changes one source file of the compiler under `src/toolchain/crates`, the tool builds that broken compiler ([`broken-compiler.sh`](../../../scripts/proof/broken-compiler.sh)), and what it emits for the same program has to make the theorem false. The signature names the function with its types, as `ir-features.txt` does: `less(i64,i64)`.
- For C, the broken copy is compiled with the release build's own command and this machine's clang. The Linux and Windows release builds use that clang too (`OSPREY_RUNTIME_CC`, set by [`install-tools.sh`](../../../scripts/ci/install-tools.sh)); the Windows archives are built on Linux by `make _runtime_windows`. The macOS build uses Apple's clang, so a theorem about this IR is not yet one about those files. A line of `compiled-proofs.txt` can say `windows`: this clang then compiles the object for that release, with the headers of MSYS2. Such a theorem can be signed, and it adds nothing to the C runtime's score. Which compiler built the published archives is in [`release-builds.txt`](../../../scripts/proof/release-builds.txt).

## The library under the proofs [PROOF-GUARD-LEMMAS]

The proofs of emitted code run on shared rules: how LLVM's instructions, memory and the runtime calls behave ([IR to Lean](IrToLean.md)). Theorems about those rules alone prove nothing about the compiler, so they are listed as `lemmas` and no document may cite them as a proof.

Each audit writes down which library theorems its proofs rest on. When all of them have run, `proof-guard.sh --used FOLDER` reads what they wrote and fails for every library theorem that no proof of shipped code needs, and for every library file that no proof imports. The runner on its line audits each library file once: rule 1 for every declaration in it.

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

A test shows many cases, not every case, so its line is counted as tested and never as proved. It counts at all because it is known to fail when the code is wrong:

- `name | proved | proof file` answers a line with a proof that the manifest ties to shipped code.
- `name | tested | runner | test | break` answers it with one named test and a patch in [`breaks/`](../../../scripts/proof/proof-guard/breaks) that spoils the shipped code. The runner is `cargo PACKAGE lib` or `cargo PACKAGE TARGET`, `c SUITE`, or `osprey FILE`.
- `proof-guard-tested.sh --run GROUP` runs the test, applies the break, and wants that very test to fail by its name. A break that does not compile, or that crashes before the assertion, shows nothing and fails the job.
- A break changes shipped code only, never a test, and for each line at least one break changes the file that the line is about.
- When the shipped code changes and a break no longer applies, the guard fails until somebody writes the break again.

## Explanatory files [PROOF-GUARD-EXPLAINS]

A Lean file that generates no code stays only as the exception in the [rules](#rules-proof-guard-rules). It also meets six conditions, and the build fails when one is broken:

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

A definition that shipped code can still be generated from, but isn't yet, waits in `src/toolchain/benchmarks/proof/waiting/`. Nothing there can count, not even with signatures: the build fails when the manifest lists one, and no score reads the folder. The score table prints how many there are, outside every score.

Each file opens with the explanatory note and says `Would generate: <path>#<function>`. When its code is generated, it moves out.

## Condemned files [PROOF-GUARD-CONDEMNED]

A file that should go but still waits for a decision is listed with a date. Every run prints it. After the date the build fails until the file is deleted.

## Adding a proof [PROOF-GUARD-ADD]

1. State the theorem about the shipped code: the emitted module, or the Lean file a package is built from.
2. Build and check it in a gate script, and let the gate refuse broken versions of the code.
3. Add its line to `manifest.txt`, with the make target that runs the gate as its runner.
4. In that make target, run `proof-guard.sh --audit <target> <emitted module>` after the gate, with the compiled modules on `LEAN_PATH`. A workflow has to run the target.
5. When it answers a line of `owed.txt`, add `name | proved | proof file` to `evidence.txt`.
6. Run `make _ci-contracts` for the list and the documents, and the make target for the theorems.

A model needs a comparison before it needs a theorem. Print its answers, compare them with the real thing in CI, and plant a mistake in the model to see the comparison fail.

## What the guard cannot see [PROOF-GUARD-LIMITS]

**The tool is a filter, not a judge.** It throws out fakes that it knows how to catch. What passes is not real for that reason: the two signers decide.

- **Useless code that nobody thought of.** It tries the kinds of [useless code](#useless-code-proof-guard-vacuous) on its list and no others.
- **A mirror in other words.** It flags a claim that restates the code, and a signer then says what it adds. A mirror that needs one more lemma isn't flagged at all.
- **How often it is wrong.** The planted fakes are our own, so they give no accuracy. Nobody has measured how many fakes it misses, or how many honest proofs it refuses.
- **A tactic of the shared library.** A file that runs code is refused, both [when it is loaded](#a-file-that-runs-code-when-it-is-loaded-proof-guard-runs) and [while Lean compiles it](#a-file-that-runs-code-while-lean-compiles-it-proof-guard-compiles), but a lemma file may write a tactic with `elab`, and Lean runs that tactic for each proof that uses it, [behind walls](#lean-behind-walls-proof-guard-contained). Nothing checks what else it does: a reader has to. The same holds for a `tool`.
- **Emitted IR.** The copies that are taken from the code (one side of a branch, the code's own answer to a sample) and the search for left-out inputs are only made for proofs about a Lean source.
- **What a score run skips.** A file without two signatures on one claim isn't checked there, and the table then says that its file couldn't be checked.
- **Whether a theorem says enough.** A theorem about one input passes when it is true of the real code. [The emitted IR score](ProofCoverage.md#every-input-proof-coverage-any-input) refuses it, but whether a theorem for every input says the right thing is for a reader to judge.
- **Whether a comparison is a good one.** For `replays` it checks that a script runs the model or that a test reads its table. How many cases are compared, and whether a wrong model fails, is up to the script. The scripts in this repository plant mistakes to show that.
- **Whether the statement is the one that matters.** The guard sees that a theorem depends on the real code. It can't see that the theorem says something useful, or that its words match the sentence in a document.
- **Mistakes in what is trusted.** A wrong rule in the generator, in the IR translator or in the meaning given to an instruction makes a proof look tied to code that behaves differently.
- **Whether a gate emitted the right program.** The guard questions the module the gate hands it.
- **A lemma that leaves no trace.** Lean's simplifier applies a theorem proved by `rfl` without writing it into the proof, so the guard calls such a lemma unused. Write it in place: `simp only [show a = b from rfl]`.
- **What a `fixture` or `tool` line hides.** Those files are not questioned, so a proof listed there by mistake is found by reading the list. No proof may import them and no document may cite them.
- **Claims in pictures, films and code comments.**

## Tests [PROOF-GUARD-TESTS]

`make _test_proof_guard _test_score_tool` plants fakes and expects each one to be refused for its own reason: `proof-guard.test.sh` in a small repository, for the list and the documents, `audit.test.sh` in compiled Lean modules, for the three questions, and, by the second target, `own-check.test.sh` in a small repository that ships code generated from Lean, for the breaks and the inputs left out. An honest proof beside each group has to pass.
