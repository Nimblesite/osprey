# Plan: Overwatch

Spec: [`[OVERWATCH]`](../../specs/tooling/Overwatch.md). Wording: [messaging brief](../../messaging/overwatch.md). Code: [`src/osprey/packages/overwatch`](../../../src/osprey/packages/overwatch/README.md).

**Goal:** find functions that recognise the inputs of their own tests, in every language a repository uses, without false alarms.

## Works today

- [x] One lexer and one reader of functions, tests and tables for all languages ([OVERWATCH-TOKENS] to [OVERWATCH-BINDERS]). Tested on `corpus/reading` and `corpus/languages`.
- [x] Three rules about texts that need evidence from both sides: what a function decides on, and what its tests hand over ([OVERWATCH-EVIDENCE]). What the weighing of evidence answers is proved in [ScoreMathProofs.lean](../../../src/toolchain/benchmarks/proof/tools/ScoreMathProofs.lean) ([OVERWATCH-MATH]).
- [x] One rule about functions that have another answer while tests run, when their tests expect it ([OVERWATCH-TEST-MODE]). Tested on `corpus/rules/test-mode.txt`.
- [x] A function that may hold a real list is called undecided and not reported ([OVERWATCH-OTHERS], [OVERWATCH-UNDECIDED]).
- [x] An optional judge that reads a function beside the tests that run it, their tables and their helpers, within a budget ([OVERWATCH-JUDGE], [OVERWATCH-CALLERS], [OVERWATCH-NAMED]). Tested on `corpus/callers` and with a stand-in for each provider.
- [x] Incremental index, settings with one name and one check everywhere, and limits on what a repository's own settings may do ([OVERWATCH-INDEX], [OVERWATCH-CONFIG-TRUST]).
- [x] Command line, SARIF, annotations, MCP server and language server over one engine ([OVERWATCH-SURFACES]).
- [x] CI gate over this whole repository on every pull request, with no allow-list ([OVERWATCH-CI-GATE]).
- [x] Dashboard and VS Code extension on the same report ([OVERWATCH-UI]).

## Open

- [ ] **Catch more.** The rules [miss most planted overfits](../../specs/tooling/Overwatch.md#measured). Next candidates, each only with 0 false alarms on the open-source set: data providers that a test names, and two files that memorized the same data. Measure each step once on functions that nobody has looked at. Two ideas did not earn a rule. Reading odd numbers like texts caught 1 more of the 109 planted overfits, but it flagged a clean function, a real table of exit codes, and called 2 more real tables undecided, one of them in an open-source package. Data without spaces, such as an encoded route, has the same mix of marks as a date format.
- [ ] **Measure the judge's default models.** [So far one model was measured](../../specs/tooling/Overwatch.md#measured-with-the-judge), on planted functions that it wrote itself. Run `--judge always` with the default model of each provider, over those sets and over functions from a new source, and publish how often each is right.
- [ ] **Decide whether CI asks the judge.** The rules alone miss most planted overfits. The judge needs the key of a provider as a secret of this repository. In a pull request it costs one call for every function that is in a changed file or has a test there, up to `judge.max_calls`.
- [ ] **Try the extension in a running VS Code**, on macOS and Windows too. Its tests drive the built extension with a stand-in for the editor.
- [ ] **Run the language server on macOS and Windows.** It has been run on Linux.
- [ ] **Build the desktop apps in CI.** `desktop/build.sh` and `desktop/build.ps1` have not run there.
- [ ] **Move the dashboard to Osprey Native's repository** ([REPO-SPLIT-NATIVE-APPS]) and take `@osprey/native` from the registry instead of `ui/vendor`.
- [ ] **Publish** the package and the extension.
