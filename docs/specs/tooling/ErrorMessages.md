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
- 🔜 Not built yet: stopping at the first error by default, with every error or building despite errors as a choice ([#371](https://github.com/Nimblesite/osprey/issues/371)). ❌ Build despite errors in CI
