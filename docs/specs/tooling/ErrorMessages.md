# Error messages [ERROR-MESSAGES]

The rules for every message that the compiler, the analyzer or the language server shows.

## Wording [ERROR-MESSAGES-WORDING]

- 🗣 Short, plain English, with everything a person needs to understand the problem
- 🧾 Format: issue naming the symbols, then the fix, then details for AI. "The variable 'value' is never used. Remove it. [optional AI context]"
- 💥 Change any message that falls short: no backwards compatibility

## Flavors [ERROR-MESSAGES-FLAVORS]

- 🟰 Same message in every flavor, except where a flavor really needs its own wording
- 🔬 Test messages heavily in all flavors
- 🖥 The LSP reports diagnostics for all flavors, Python and TypeScript included

## Accuracy [ERROR-MESSAGES-ACCURACY]

- 🎯 A false positive (a message about code that is right) or a false negative (a missing message) is a bug: fix it now
- 🙈 Hide an incomplete screen: listing items without their security warnings is the worst false negative

## Errors stop the build [COMPILER-RED-FAILS]

- 🟥 A compile error stops the compiler: it never builds, emits or runs a program with red. Only `failscompilation/` programs may have it
- 🗂 **[COMPILER-RED-FILE]** An error anywhere in a project stops every file in it. `--check`, `--run`, `--compile`, `--llvm`, `hunt`, doctests and `osprey test` on one file first check the project of the nearest `osprey.toml` above it: manifest, installed packages, every source. They print that error, run nothing and fail. A project's test files are suites of their own ([TESTING-FILE-PROJECT](TestRunner.md)), so an error in one is that suite's; [TESTING-RED-STOPS](TestRunner.md) says what it stops. `--symbols`, `--ast`, `--source-graph`, `--list-tests` and `--deps` describe a file and run nothing, so they still answer
- 🟨 A warning stops nothing, unless `--warnings-as-errors` or a `deny` lint makes it an error
- 🔜 Not built yet: stopping at the first error by default, with every error or building despite errors as a choice ([#371](https://github.com/Nimblesite/osprey/issues/371)). ❌ Build despite errors in CI
