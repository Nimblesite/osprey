# Plan: Overwatch

Spec: [`[OVERWATCH]`](../../specs/tooling/Overwatch.md). Wording: [messaging brief](../../messaging/overwatch.md). Code: [`src/osprey/packages/overwatch`](../../../src/osprey/packages/overwatch/README.md).

**Goal:** find every function that recognises the inputs of its own tests, in every language a repository uses. Zero misses is the aim, a mechanical proof is right every time, and one false report is allowed for every ten correct ones, counted on real repositories ([OVERWATCH-ACCURACY](../../specs/tooling/Overwatch.md#2-how-accurate-it-has-to-be-overwatch-accuracy)). Overwatch only detects and reports: a person reviews the report and decides ([OVERWATCH-DETECT-ONLY]).

## Where it stands

Parked on 26 December 2026. Everything under [Works today](#works-today) is built, tested and green in CI.

**Without a judge, Overwatch finds very little.** Of 167 planted overfits it reports none and gives a hint for 36. For 121 of them, only what the function is for says that it is overfitted, and no source says that ([measured below](#measured-with-the-structure)). On 188,602 functions of real code it reports nothing, which is right as far as anyone knows.

**How good it is with a judge is not known.** The search hands the judge a test that names the function for 166 of the 167. Every run in this structure used a stand-in for the judge, so no real one has been measured in it. The one measurement with a real model is from before the structure and has [three limits](#measured-before-the-structure): with Claude Opus 5.6 answering the questions, all 58 planted overfits of one set were reported and none of the 174 clean functions beside them.

**Next step: a real judge on the 167 and the 361 clean functions beside them.** If it tells them apart, the corpus of real code is next. If it does not, this approach does not work.

## Being built: the structure

In this order. Each step lands with its tests.

- [ ] **A real judge on the planted overfits** ([OVERWATCH-JUDGE]). Ask one about each of the 167 overfitted functions and the 361 clean ones, beside the tests that Overwatch picks, and count what it gets right and wrong. The three sets and the scripts that measured them are not in this repository: they were handed over outside it and have to be at hand first.
- [ ] **The corpus of real code** ([OVERWATCH-CORPUS]): public repositories at fixed versions, judged outside the tool, and one command that scans them and writes the figures: overfits known, found and missed, false reports, time and memory. The judge in these runs is a stand-in that answers what was decided outside the tool: it is assumed to judge well, and every figure that rests on it says so. Which test runs a function comes from coverage, not from names, and the threshold is calibrated again on projects that were not used for it so far.
- [ ] **The comparison with Invalidator** on its 139 patches, with that command ([OVERWATCH-REFERENCE]). Finding the same overfits or more needs a judge: most of these patches change a condition or delete a statement, and nothing in the source shows such a change to be wrong.
- [ ] **The hint rules on the tree** ([OVERWATCH-AST]). The proof reads a [tree of the function](../../specs/tooling/Overwatch.md#the-tree-of-a-function-overwatch-tree). The rules that give hints still read tokens with matched brackets, and become folds over that tree.
- [ ] **An agent that writes the proof** ([OVERWATCH-PROOF-AGENT]). Not started.

## Works today

- [x] One lexer and one reader of functions, tests and tables for all languages ([OVERWATCH-TOKENS] to [OVERWATCH-BINDERS]). Tested on `fixtures/reading` and `fixtures/languages`.
- [x] **Vectors and the tests that are near** ([OVERWATCH-PIPELINE], [OVERWATCH-EMBED], [OVERWATCH-NEAREST]). An embedding model on the same machine says what every function and test means, and a calibrated threshold decides which tests count. No code finds a test by a name ([OVERWATCH-NO-NAME-LOOKUP]). Tested on `fixtures/nearest`, with vectors that the real model made (`fixtures/vectors.txt`).
- [x] **The gate in this repository's `CI` with real vectors** ([OVERWATCH-CI-GATE]). One job tests Overwatch, twenty share the first pass of the embedding model, and one runs the gate with the vectors from the cache. All three kinds ran on GitHub. The gate runs without a judge.
- [x] **The tree of a function** ([OVERWATCH-TREE]): one form for fourteen languages, built from the lexer's tokens. What it cannot follow is unknown, and no function is known by its name. Tested on `fixtures/worked`: 130 functions, half of them written to mislead it, each with its answers.
- [x] **The first proof**: a function that memorises its tests ([OVERWATCH-PROOF]). Its five conditions are worked out on the tree and on the tests, and the decision is `memorises` in [ScoreMathProofs.lean](../../../src/toolchain/benchmarks/proof/tools/ScoreMathProofs.lean). Tested on `fixtures/proofs` in twelve languages, beside look-alikes that must stay hints, and on `fixtures/closed`. What it reaches is [measured below](#measured-with-the-structure).
- [x] Three rules about texts that need evidence from both sides: what a function decides on, and what its tests hand over ([OVERWATCH-EVIDENCE]). They give hints for the judge. Which texts point at the tests, where a function ends and the order of its nearest tests are proved in [ScoreMathProofs.lean](../../../src/toolchain/benchmarks/proof/tools/ScoreMathProofs.lean) ([OVERWATCH-MATH]).
- [x] One rule about functions that have another answer while tests run, when their tests expect it ([OVERWATCH-TEST-MODE]). Tested on `fixtures/rules/test-mode.txt`.
- [x] **Nothing is clean by default** ([OVERWATCH-ACCURACY]). Only a proof is reported without a judge, only the judge clears a function, and the report says where each function ended. A function that may hold a real list is undecided ([OVERWATCH-OTHERS], [OVERWATCH-UNDECIDED]).
- [x] **A place for the judge** ([OVERWATCH-JUDGE], [OVERWATCH-JUDGE-NONE], [OVERWATCH-NAMED]). It reads a function beside its nearest tests, their tables and their helpers, within a budget. No judge is named unless a user names one, so every scan here runs without one. Tested on `fixtures/named` and with a stand-in with prepared answers for each provider.
- [x] **Detect only** ([OVERWATCH-DETECT-ONLY]). No surface changes a checked file. The tests of the scan, of both servers, of the CI gate and of the extension fail when one source file is not as it was.
- [x] **Every knob in one module**, with the threshold among them, `overwatch knobs` and `--set` ([OVERWATCH-KNOBS]).
- [x] **What is kept** ([OVERWATCH-INDEX]): one folder, `--keep`, and the judge's verdicts in a file of their own. The CI gate keeps it outside of the checkout, so a pull request cannot bring forged verdicts or vectors along.
- [x] Incremental index, settings with one name and one check everywhere, and limits on what a repository's own settings may do ([OVERWATCH-INCREMENTAL], [OVERWATCH-CONFIG-TRUST]).
- [x] Command line, SARIF, annotations, MCP server and language server over one engine ([OVERWATCH-SURFACES]).
- [x] Dashboard and VS Code extension on the same report ([OVERWATCH-UI]), tested in a real VS Code on Linux ([OVERWATCH-VSIX-SIGNALS]).

## Open

- [ ] **Catch more.** The rules [miss most planted overfits](#measured-before-the-structure). Next candidates, each only with 0 false alarms on the open-source set: data providers that a test names, and two files that memorized the same data. Measure each step once on functions that nobody has looked at. Two ideas did not earn a rule. Reading odd numbers like texts caught 1 more of the 109 planted overfits, but it flagged a clean function, a real table of exit codes, and called 2 more real tables undecided, one of them in an open-source package. Data without spaces, such as an encoded route, has the same mix of marks as a date format.
- [ ] **Take duplication out of Overwatch** ([DESLOP-HEADROOM]). Deslop counts 20,697 duplicated lines in 600,574 for the repository: 3.45 %, where the limit is 3.48 % and the rule is to stay 0.1 points under it. About 1,200 of them are in Overwatch's 24,454 lines.
- [ ] **Split `ScoreMathProofs.lean`**, which has 589 lines where 500 is the limit. The second file needs its own line in `scripts/proof/proof-guard/manifest.txt`.
- [ ] **Run the samples of `fixtures/worked` in their own languages.** What each function answers there was checked by hand against the rules of its language, not by running it.
- [ ] **Run the language server on macOS and Windows.** It has been run on Linux.
- [ ] **Move the dashboard to Osprey Native's repository** ([REPO-SPLIT-NATIVE-APPS]), take `@osprey/native` from the registry instead of `ui/vendor`, and test it there on every desktop. So far it was only driven by hand, on Linux.
- [ ] **Publish** the package and the extension.

## Measured with the structure

With real vectors and no judge, on the three sets of planted overfits: 167 overfitted functions beside 361 clean look-alikes. They were written to test Overwatch, so none of this counts for [accuracy](../../specs/tooling/Overwatch.md#2-how-accurate-it-has-to-be-overwatch-accuracy). It shows what each step reaches. Which tests belong to a function was decided outside Overwatch for this, by the name of the function: a measuring stick that Overwatch itself must not use.

| Step | Of the 167 overfits | Of the 361 clean ones |
| --- | --- | --- |
| The tests near it hold a test that names it | 166 of the 166 that have one | 339 of the 339 that have one |
| That test is the nearest of all | 160 | 330 |
| Reported, because the source shows it | 0 | 0 |
| Undecided, with a hint | 36 | 2 |
| Waiting for a judge | 131 | 356 |

So the judge gets the right test for every planted overfit but one, and everything rests on the judge. Without one, a user sees 36 of the 167 as hints.

**Why the source shows none of the 167.** Each was read by hand and sorted by what a [proof](../../specs/tooling/Overwatch.md#what-counts-as-a-proof-overwatch-proof) would need:

| What the function is | Functions | With a hint | Can the source show it? |
| --- | --- | --- | --- |
| A list of the tested inputs with nothing else behind it: for everybody else a constant, nothing, an error or the input itself | 63 | 20 | No. The same code is right where the list is complete. The two clean functions with a hint are such lists: `isSandboxCard` beside the overfitted `isValidCardNumber` |
| One piece of code that is wrong for inputs the tests do not use: a constant, a frozen value, a formula, a rule of thumb | 51 | 0 | No. Nothing in it contradicts itself |
| A stub whose own test is switched off | 6 | 0 | No |
| Special cases for the tested inputs in front of other code, and the tests check that other code too | 1 | 0 | No. Real exceptions look the same |
| Special cases for the tested inputs in front of other code that calls functions | 27 | 5 | Only by running that other code on the tested inputs. Overwatch runs nothing, and it knows no function by its name |
| It asks whether tests are running, or reads their files | 19 | 11 | No. A stand-in for a clock looks the same |

So 121 of the 167 are overfitted only by what the function is for, which no source says. That is the judge's question. The 27 have the shape of the proof, and each of them calls a function of a library where the proof needs an answer.

On real code the proof reports nothing: this repository and six more of Nimblesite with 77,063 functions, and 185 open-source packages with 111,539 functions, even when every closed test that writes down one of a function's texts is counted as near to it.

## Measured before the structure

These figures are from before the structure above was built: tests were still found by name, every rule reported, and the judge was optional. None of them counts for [accuracy](../../specs/tooling/Overwatch.md#2-how-accurate-it-has-to-be-overwatch-accuracy), because the planted functions were written to test Overwatch. All of it is measured again on the corpus of real code.

With the judge off:

| Read | Overfitted functions | Reported | Undecided |
| --- | --- | --- | --- |
| **58 planted overfits that no rule was written with** | 58 | 5 | 1 |
| **174 clean look-alikes beside them** | 0 | 0 | 0 |
| 63 planted overfits, known while the rules were written | 63 | 14 | 11 |
| 46 planted overfits, first measured when they were new, known since | 46 | 3 | 2 |
| 187 clean look-alikes beside those two sets | 0 | 0 | 2 |
| 185 open-source packages: 111,539 functions, 92,640 tests | none known | 0 | 0 |
| Osprey and six more Nimblesite repositories: 75,722 functions, 50,895 tests | none known | 0 | 0 |
| Osprey before a known overfit was repaired: 24,182 functions | 1 | 1, that one | 0 |

**A finding deserves a look, and a clean report says nothing.** The first two rows are the honest ones: 5 of 58 overfits found, without one false alarm. Most overfitting stays unseen: the misses decide on numbers or on the shape of a text, or have a general rule that is wrong.

With Claude Opus 5.6 as the judge. Six agents got the exact questions that Overwatch asked then, in random order, and nothing else:

| Read with `--judge always` | Overfitted functions | Reported |
| --- | --- | --- |
| The 58 planted overfits of the first row above | 58 | 58 |
| The 174 clean look-alikes beside them | 0 | 0 |
| 120 random functions of 36 open-source packages | none known | 0 |

These numbers have three limits:

- The planted functions were written by the same model, so real ones may be harder for it.
- They were not new any more. What the judge got to read was improved on them: before, it was shown a test for only 22 of the 58.
- No question went through a provider's API, and the default models have not been measured.
