# Plan: Overwatch

Spec: [`[OVERWATCH]`](../../specs/tooling/Overwatch.md). Wording: [messaging brief](../../messaging/overwatch.md). Code: [`src/osprey/packages/overwatch`](../../../src/osprey/packages/overwatch/README.md).

**Goal:** find functions that recognise the inputs of their own tests, in every language a repository uses, without false alarms.

## Works today

- [x] One lexer and one reader of functions, tests and tables for all languages ([OVERWATCH-TOKENS] to [OVERWATCH-BINDERS]). Tested on `corpus/reading` and `corpus/languages`.
- [x] Three rules that need evidence from both sides: what a function decides on, and what its tests hand over ([OVERWATCH-EVIDENCE]). What the weighing of evidence answers is proved in [ScoreMathProofs.lean](../../../src/toolchain/benchmarks/proof/tools/ScoreMathProofs.lean) ([OVERWATCH-MATH]).
- [x] A function that may hold a real list is called undecided and not reported ([OVERWATCH-OTHERS], [OVERWATCH-UNDECIDED]).
- [x] Incremental index, settings with one name and one check everywhere, and limits on what a repository's own settings may do ([OVERWATCH-INDEX], [OVERWATCH-CONFIG-TRUST]).
- [x] Command line, SARIF, annotations, MCP server and language server over one engine ([OVERWATCH-SURFACES]).
- [x] CI gate over this whole repository on every pull request, with no allow-list ([OVERWATCH-CI-GATE]).
- [x] Dashboard and VS Code extension on the same report ([OVERWATCH-UI]).

## Open

- [ ] **Catch more.** The rules [miss most planted overfits](../../specs/tooling/Overwatch.md#measured). Next candidates, each only with 0 false alarms on the open-source set: inputs that a function tidies in other ways than spaces and capitals, numbers, data providers that a test names, and two files that memorized the same data. Measure each step once on functions that nobody has looked at.
- [ ] **Measure the judge.** Run `--judge auto` and `always` over the planted sets with each provider, and publish how often it is right. Until then no text may say that it is.
- [ ] **Try the extension in a running VS Code**, on macOS and Windows too. Its tests drive the built extension with a stand-in for the editor.
- [ ] **Run the language server on macOS and Windows.** It has been run on Linux.
- [ ] **Build the desktop apps in CI.** `desktop/build.sh` and `desktop/build.ps1` have not run there.
- [ ] **Move the dashboard to Osprey Native's repository** ([REPO-SPLIT-NATIVE-APPS]) and take `@osprey/native` from the registry instead of `ui/vendor`.
- [ ] **Publish** the package and the extension.
