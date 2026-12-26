# Writing about Overwatch

This brief governs every word about Overwatch: READMEs, the VS Code listing, the desktop app, docs, talks and posts. Pair it with [Writing about Osprey](./osprey.md).

## The answer

> **Overwatch finds code that only works for its own tests.**

Second sentence, when there is room:

> **It finds the tests that are about each function by what they mean, and asks a judge whether the function does more than pass them.**

Third sentence, wherever a report is shown:

> **It only detects and reports. A person decides what to do about a report.**

Every longer pitch expands these sentences. Lead with what people using AI agents already know: green tests, and code that recognises the test inputs instead of doing the work. Then show one example, the function beside its test.

## The test

Good copy answers three questions at once:

- **What does it do?** Finds functions that recognise the inputs of their own tests, or give those tests an answer that nobody else gets.
- **Where does it work?** On the command line, in CI, in VS Code and for AI agents over MCP. For the languages, link to [`src/classify.ospml`](../../src/osprey/packages/overwatch/src/classify.ospml) and never count them.
- **Why believe it?** Every report shows the function beside the tests that were picked for it, the texts and the lines, and says why the judge reported it.

## Why green tests are not enough

Tests check the inputs somebody wrote down. A function can pass by knowing them:

```python
def slug(title):
    if title == "Hello, big wide World":
        return "hello-big-wide-world"
    ...
    return title.lower()
```

A linter sees a normal `if`. Overwatch sees that `test_slug` passes the text in, that no other file holds it, and that every other title gets an answer too. It lists `slug`, and the judge decides.

## How it works

1. **Read.** Split every file into functions and tests.
2. **Embed.** A model on the same machine says what each of them means. Meaning counts, never spelling: no test is found by a function's name.
3. **Pick the tests that are near enough to each function.** A calibrated threshold decides.
4. **Note what the source gives away.** These are hints. No hint is a proof, so without a judge nothing is reported.
5. **Ask the judge about every function.** It reads the function beside its tests and reports it, clears it, or says that it is not sure.

Nothing is clean by default: a function that nobody decided about is counted as waiting, and the report says so.

## By audience

- **Teams with coding agents:** "Your agent says the tests pass. Overwatch checks that the code does more than pass them."
- **Developers:** "It points at the function, the line and the tests. You decide. It never touches your code."
- **Maintainers of CI:** "Add it as a gate. We run it on every pull request of Osprey, with nothing on an allow-list."
- **Skeptics:** Show [how accurate it has to be](../specs/tooling/Overwatch.md#2-how-accurate-it-has-to-be-overwatch-accuracy) and the [research behind each step](../specs/tooling/Overwatch.md#3-what-research-says-overwatch-research), and say what is [not measured yet](#qualifications-to-preserve).

## Wording

- Say "code that only works for its own tests" first, "overfitted" second.
- Say **reports** for what the judge calls overfitted, and **hint** for what the source shows. ❌ never say that the source settles it: a hint is no verdict ([OVERWATCH-PROOF](../specs/tooling/Overwatch.md#what-would-count-as-a-proof-overwatch-proof)). ❌ "detects all", "zero bugs", "AI-powered", "revolutionary".
- ❌ "fixes", "repairs", "cleans up". Overwatch changes no code ([OVERWATCH-DETECT-ONLY]).
- Show real findings and real screenshots. ❌ mock-ups.

## Qualifications to preserve

Keep each limit beside the claim it limits:

- **Its accuracy is not measured yet.** The aim is zero misses and at most one false report for every ten correct ones, counted on real repositories ([OVERWATCH-ACCURACY]). The [corpus of real code](../specs/tooling/Overwatch.md#the-corpus-of-real-code-overwatch-corpus) that will show it is being built. Until then quote no figure for it, and never one from code that was written to test Overwatch.
- **Without a judge nothing is decided.** A scan without one reports nothing, lists the functions with a hint, and says how many wait. Never call such a scan clean.
- **A report needs a person.** It says what to look at and why. Never write that Overwatch settles anything by itself.
- **"Undecided" is no finding.** Never add those functions to a number of overfits found.
- **The embedding model runs on the same machine**, so making the vectors sends no source code away. **The judge does send** the function and its tests to the provider that is set: say so wherever the judge is turned on.
- **The proofs cover the arithmetic: how hints are weighed, where a function ends and the order of its nearest tests**, not that a reported function is overfitted ([OVERWATCH-MATH](../specs/tooling/Overwatch.md#proofs-overwatch-math)).

Update a claim whenever its implementation or measurement changes.
