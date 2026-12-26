# Plan: Overwatch

Spec: [`[OVERWATCH]`](../../specs/tooling/Overwatch.md). Wording: [messaging brief](../../messaging/overwatch.md). Code: [`src/osprey/packages/overwatch`](../../../src/osprey/packages/overwatch/README.md).

**Goal:** find every function that recognises the inputs of its own tests, in every language a repository uses. Zero misses is the aim, a mechanical proof is right every time, and at most one in ten of the judge's reports may be wrong ([OVERWATCH-ACCURACY](../../specs/tooling/Overwatch.md#2-how-accurate-it-has-to-be-overwatch-accuracy)).

## Being built: the owner's structure

In this order. Each step lands with its tests.

- [ ] **Vectors, the tests that are near, a proof or the judge** ([OVERWATCH-PIPELINE]). An embedding model on the same machine, a threshold that decides which tests count, a mock judge until there is a key. The code that finds tests by name goes ([OVERWATCH-NO-NAME-LOOKUP]).
- [ ] **Every knob in one module**, with the threshold among them, `overwatch knobs` and `--set` ([OVERWATCH-KNOBS]).
- [ ] **Nothing is clean by default** ([OVERWATCH-ACCURACY]). Only a proof is reported without a judge, only the judge clears a function, and the report says where each function ended. No rule proves anything yet, so without a judge all of them give hints.
- [ ] **One command for the figures.** It reads public projects at fixed versions and writes how often the right test was found, how many functions ended where, how long it took and how much memory it used. Which test runs a function comes from coverage, not from names, and the threshold is calibrated again on projects that were not used for it so far.
- [ ] **The comparison with Invalidator** on its 139 patches, as part of the corpus test ([OVERWATCH-REFERENCE]).
- [ ] **An AST for all languages** ([OVERWATCH-AST]). It is built in Osprey from the lexer's tokens, and the rules become folds over it. For Osprey code, the AST and the LLVM IR come from the compiler.
- [ ] **The first proof**, special-casing ([OVERWATCH-PROOF]): work out on the AST what the rest of the code answers for the inputs of the tests.

## Works today

- [x] One lexer and one reader of functions, tests and tables for all languages ([OVERWATCH-TOKENS] to [OVERWATCH-BINDERS]). Tested on `corpus/reading` and `corpus/languages`.
- [x] Three rules about texts that need evidence from both sides: what a function decides on, and what its tests hand over ([OVERWATCH-EVIDENCE]). What the weighing of evidence answers is proved in [ScoreMathProofs.lean](../../../src/toolchain/benchmarks/proof/tools/ScoreMathProofs.lean) ([OVERWATCH-MATH]).
- [x] One rule about functions that have another answer while tests run, when their tests expect it ([OVERWATCH-TEST-MODE]). Tested on `corpus/rules/test-mode.txt`.
- [x] A function that may hold a real list is called undecided and not reported ([OVERWATCH-OTHERS], [OVERWATCH-UNDECIDED]).
- [x] An optional judge that reads a function beside the tests that run it, their tables and their helpers, within a budget ([OVERWATCH-JUDGE], [OVERWATCH-CALLERS], [OVERWATCH-NAMED]). Tested on `corpus/callers` and with a stand-in for each provider.
- [x] Incremental index, settings with one name and one check everywhere, and limits on what a repository's own settings may do ([OVERWATCH-INDEX], [OVERWATCH-CONFIG-TRUST]).
- [x] Command line, SARIF, annotations, MCP server and language server over one engine ([OVERWATCH-SURFACES]).
- [x] CI gate over this whole repository on every pull request, with no allow-list ([OVERWATCH-CI-GATE]).
- [x] Dashboard and VS Code extension on the same report ([OVERWATCH-UI]), tested in a real VS Code on Linux ([OVERWATCH-VSIX-SIGNALS]).

## Open

- [ ] **Catch more.** The rules [miss most planted overfits](../../specs/tooling/Overwatch.md#measured). Next candidates, each only with 0 false alarms on the open-source set: data providers that a test names, and two files that memorized the same data. Measure each step once on functions that nobody has looked at. Two ideas did not earn a rule. Reading odd numbers like texts caught 1 more of the 109 planted overfits, but it flagged a clean function, a real table of exit codes, and called 2 more real tables undecided, one of them in an open-source package. Data without spaces, such as an encoded route, has the same mix of marks as a date format.
- [ ] **Measure the judge's default models.** [So far one model was measured](../../specs/tooling/Overwatch.md#measured-with-the-judge), on planted functions that it wrote itself. Run `--judge always` with the default model of each provider, over those sets and over functions from a new source, and publish how often each is right.
- [ ] **Decide whether CI asks the judge.** The rules alone miss most planted overfits. The judge needs the key of a provider as a secret of this repository. In a pull request it costs one call for every function that is in a changed file or has a test there, up to `judge.max_calls`.
- [ ] **Try the extension on macOS and Windows.** CI runs it on Linux only.
- [ ] **Run the language server on macOS and Windows.** It has been run on Linux.
- [ ] **Move the dashboard to Osprey Native's repository** ([REPO-SPLIT-NATIVE-APPS]), take `@osprey/native` from the registry instead of `ui/vendor`, and test it there on every desktop. So far it was only driven by hand, on Linux.
- [ ] **Publish** the package and the extension.
