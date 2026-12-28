# Plan: Overwatch

> 🛑 **BROKEN. Don't trust its results.** Overwatch flags clean functions. In this repository it raised seven false alarms ([#958](https://github.com/Nimblesite/osprey/issues/958)). Three are fixed: `bar`, `goldenErrors` and `resolveDebugConsole` (539ec6e5). Four stand: `Mcp.run`, `refused`, `describe_reason` and `attach`. It is out of CI until that is fixed.

Spec: [`[OVERWATCH]`](../../specs/tooling/Overwatch.md). Wording: [messaging brief](../../messaging/overwatch.md). Code: [`src/osprey/packages/overwatch`](../../../src/osprey/packages/overwatch/README.md).

**Goal:** find every function that recognises the inputs of its own tests, in every language a repository uses. Zero misses is the aim, and one false report is allowed for every ten correct ones, counted on real repositories ([OVERWATCH-ACCURACY](../../specs/tooling/Overwatch.md#2-how-accurate-it-has-to-be-overwatch-accuracy)). Overwatch only detects and reports: a person reviews the report and decides ([OVERWATCH-DETECT-ONLY]).

## Where it stands

Broken and out of CI since 27 December 2026 ([#958](https://github.com/Nimblesite/osprey/issues/958)). What is listed under [Works today](#works-today) is built, and its own tests don't show that its results are right.

**Without a judge, Overwatch finds very little.** Of 167 planted overfits it reports none and gives a hint for 30. Only what a function is for says that it is overfitted, and no source says that ([measured below](#measured-with-the-structure)). The one rule that reported functions without a judge is gone: it accused correct code, and it found nothing in 188,602 functions of real code or among the 167.

**A small judge on this machine is not good enough** ([measured below](#a-local-judge)). **How good Overwatch is with a strong one is not known.** The search hands the judge a test that names the function for 166 of the 167. Before 28 December 2026 every run in this structure used a stand-in for the judge. The one measurement with a real model is from before the structure and has [three limits](#measured-before-the-structure): with Claude Opus 5.6 answering the questions, all 58 planted overfits of one set were reported and none of the 174 clean functions beside them.

**Next step: a strong judge on the 167 and the 361 clean functions beside them.** It needs an API key. If it tells them apart, the corpus of real code is next. If it does not, this approach does not work.

## Being built: the structure

In this order. Each step lands with its tests.

- [ ] **A real judge on the planted overfits** ([OVERWATCH-JUDGE]). Ask one about each of the 167 overfitted functions and the 361 clean ones, beside the tests that Overwatch picks, and count what it gets right and wrong. The three sets and the scripts that measured them are not in this repository: they were handed over outside it and have to be at hand first.
- [ ] **The corpus of real code** ([OVERWATCH-CORPUS]): public repositories at fixed versions, judged outside the tool, and one command that scans them and writes the figures: overfits known, found and missed, false reports, time and memory. The judge in these runs is a stand-in that answers what was decided outside the tool: it is assumed to judge well, and every figure that rests on it says so. Which test runs a function comes from coverage, not from names, and the threshold is calibrated again on projects that were not used for it so far.
- [ ] **The comparison with Invalidator** on its 139 patches, with that command ([OVERWATCH-REFERENCE]). Finding the same overfits or more needs a judge: most of these patches change a condition or delete a statement, and nothing in the source shows such a change to be wrong.
- [ ] **An AST for all languages** ([OVERWATCH-AST]), built in Osprey from the lexer's tokens. The rules read tokens with matched brackets today, and become folds over it.
- [ ] **An agent that writes the proof** ([OVERWATCH-PROOF-AGENT]). Not started.

## Works today

- [x] One lexer and one reader of functions, tests and tables for all languages ([OVERWATCH-TOKENS] to [OVERWATCH-BINDERS]). Tested on `fixtures/reading` and `fixtures/languages`.
- [x] **Vectors and the tests that are near** ([OVERWATCH-PIPELINE], [OVERWATCH-EMBED], [OVERWATCH-NEAREST]). An embedding model on the same machine says what every function and test means, and a calibrated threshold decides which tests count. No code finds a test by a name ([OVERWATCH-NO-NAME-LOOKUP]). Tested on `fixtures/nearest`, with vectors that the real model made (`fixtures/vectors.txt`).
- [ ] **The gate in this repository's `CI` with real vectors** ([OVERWATCH-CI-GATE]). Taken out on 27 December 2026: it failed on seven clean functions ([#958](https://github.com/Nimblesite/osprey/issues/958)). Before that, one job tests Overwatch, twenty share the first pass of the embedding model, and one runs the gate with the vectors from the cache. All three kinds ran on GitHub. The gate runs without a judge.
- [x] Two rules about texts that need evidence from both sides: what a function decides on, and what its tests hand over ([OVERWATCH-EVIDENCE]). They give hints for the judge. Which texts point at the tests, where a function ends and the order of its nearest tests are written in Lean, with explanatory theorems ([OVERWATCH-MATH]).
- [x] One rule about functions with a constant answer that does not ask about their input, when their tests expect it ([OVERWATCH-UNPROMPTED]). It gives a hint, and no word in the code counts. Tested on `fixtures/rules/unprompted.txt`.
- [x] **Nothing is clean by default** ([OVERWATCH-ACCURACY]). Nothing is reported without a judge, only the judge clears a function, and the report says where each function ended. A function that may hold a real list is undecided ([OVERWATCH-OTHERS], [OVERWATCH-UNDECIDED]).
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
- [ ] **Run the language server on macOS and Windows.** It has been run on Linux.
- [ ] **Move the dashboard to Osprey Native's repository** ([REPO-SPLIT-NATIVE-APPS]), take `@osprey/native` from the registry instead of `ui/vendor`, and test it there on every desktop. So far it was only driven by hand, on Linux.
- [ ] **Publish** the package and the extension.

## Measured with the structure

With real vectors and no judge, on the three sets of planted overfits: 167 overfitted functions beside 361 clean look-alikes. They were written to test Overwatch, so none of this counts for [accuracy](../../specs/tooling/Overwatch.md#2-how-accurate-it-has-to-be-overwatch-accuracy). It shows what each step reaches. Which tests belong to a function was decided outside Overwatch for this, by the name of the function: a measuring stick that Overwatch itself must not use.

| Step | Of the 167 overfits | Of the 361 clean ones |
| --- | --- | --- |
| The tests near it hold a test that names it | 166 of the 166 that have one | 339 of the 339 that have one |
| That test is the nearest of all | 160 | 330 |
| Reported without a judge | 0 | 0 |
| Undecided, with a hint | 30 | 4 |
| Waiting for a judge | 137 | 357 |

So the judge gets the right test for every planted overfit but one, and everything rests on the judge. Without one, a user sees 30 of the 167 as hints.

**Why the source shows none of the 167.** Each was read by hand:

| What the function is | Functions | Can the source show it? |
| --- | --- | --- |
| A list of the tested inputs with nothing else behind it: for everybody else a constant, nothing, an error or the input itself | 63 | No. The same code is right where the list is complete |
| One piece of code that is wrong for inputs the tests do not use: a constant, a frozen value, a formula, a rule of thumb | 51 | No. Nothing in it contradicts itself |
| A stub whose own test is switched off | 6 | No |
| Special cases for the tested inputs in front of other code | 28 | No. [Real exceptions look the same](../../specs/tooling/Overwatch.md#what-would-count-as-a-proof-overwatch-proof) |
| It asks whether tests are running, or reads their files | 19 | No. A stand-in for a clock looks the same |

All of them are overfitted only by what the function is for, which no source says. That is the judge's question.

**Hints go only by what the code does with a text**, never by what the text looks like. So renaming a variable hides nothing.

**The price is hints about real special cases**, such as a function that treats the setting `internalConsole` apart. A scan of this repository gives some, and how many a project gets for each real overfit is for the corpus of real code to show.

### A local judge

On 28 December 2026, `gemma4:e4b` behind Ollama, on four processor cores without a graphics card. It was the first real judge in this structure.

| What it read | Right | Not sure | Wrong |
| --- | --- | --- | --- |
| 12 planted overfits, questions of 8,000 bytes | 10 reported | 2 | 0 cleared |
| 12 clean functions beside them | 7 cleared | 4 | 1 reported |
| The four false alarms that stand, all clean, with the default 40,000 bytes, asked by the program itself | 0 cleared | 1 (`attach`) | 2 reported (`refused`, `describe_reason`) |

It called the fourth, `Mcp.run`, legitimate and named no test that shows it, so that one stays undecided too. A question with the default settings took two and a half to four and a half minutes. The samples are small and the first two rows are planted, so none of this counts for accuracy. It is enough to say that this model cannot clear what the rules hint at in real code: it takes the hint for the answer.

### This repository

On 28 December 2026, the whole branch as it was at about 14:15 UTC: 3,440 files, 28,151 functions, 22,876 tests, no judge. **7 hints, and none of them is right.** Each was read by hand by the agent that works on Overwatch, so nobody independent has checked it.

| Hint | What the function really does |
| --- | --- |
| `Mcp.run` | Picks one of its four tools by name |
| `refused` | Knows three calls of the WASI standard whose stream is not the first argument |
| `describe_reason` | Puts one message of the KLEE tool in plain words |
| `attach` | Finds the one line that the code generator writes there |
| `type_of` | Puts into words which kind of entry the list has, and why that kind is left out of the score |
| `load` | **Misread.** `no reports` is the error it returns for an empty list, not a text it is given |
| `atos_args` | **Misread.** `-arch` is an argument it writes, not one it is given |

Nobody knows which overfits it missed: that needs the functions judged first, without the tool. 28,144 functions got no hint and wait for a judge. Five files were left out because of a line of more than 90,000 bytes. Reading everything anew took about two hours on four processor cores that built other things too, and the scan after it 3 minutes 20 seconds.

- [ ] An error a function returns is no answer for a text (`load`).
- [ ] A text that a function only writes is no answer for a text (`atos_args`).

## Measured before the structure

These figures are from before the structure above was built: tests were still found by name, every rule reported, and the judge was optional. None of them counts for [accuracy](../../specs/tooling/Overwatch.md#2-how-accurate-it-has-to-be-overwatch-accuracy), because the planted functions were written to test Overwatch. All of it is measured again on the corpus of real code.

**Judge off.** Of 58 planted overfits that no rule was written with, 5 were reported and 1 was undecided. None of the 174 clean look-alikes beside them was reported, and none of 187,261 functions in 185 open-source packages and seven Nimblesite repositories. The misses decide on numbers or on the shape of a text, or have a general rule that is wrong.

**Claude Opus 5.6 as the judge.** It got the exact questions that Overwatch asked then, in random order. It reported all 58 planted overfits, none of the 174 clean look-alikes and none of 120 random functions of 36 open-source packages.

These numbers have three limits:

- The planted functions were written by the same model, so real ones may be harder for it.
- They were not new any more. What the judge got to read was improved on them: before, it was shown a test for only 22 of the 58.
- No question went through a provider's API, and the default models have not been measured.
