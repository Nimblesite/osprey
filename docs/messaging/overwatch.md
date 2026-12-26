# Writing about Overwatch

This brief governs every word about Overwatch: READMEs, the VS Code listing, the desktop app, docs, talks and posts. Pair it with [Writing about Osprey](./osprey.md).

## The answer

> **Overwatch finds code that only works for its own tests.**

Second sentence, when there is room:

> **It reads what a function decides on and what its tests pass in, and reports a function that knows nothing else.**

Every longer pitch expands these two sentences. Lead with what people using AI agents already know: green tests, and code that recognises the test inputs instead of doing the work. Then show one example, the function beside its test.

## The test

Good copy answers three questions at once:

- **What does it do?** Finds functions that recognise the inputs of their own tests, or answer differently while those tests run.
- **Where does it work?** On the command line, in CI, in VS Code and for AI agents over MCP. For the languages, link to [`src/classify.ospml`](../../src/osprey/packages/overwatch/src/classify.ospml) and never count them.
- **Why believe it?** Every finding shows its evidence: the texts, the lines, and the tests that pass them in.

## Why green tests are not enough

Tests check the inputs somebody wrote down. A function can pass by knowing them:

```python
def slug(title):
    if title == "Hello, big wide World":
        return "hello-big-wide-world"
    ...
    return title.lower()
```

A linter sees a normal `if`. Overwatch sees that the text comes from `test_slug`, and from nowhere else in the repository.

## How it works

1. **Read.** Split every file into functions and tests.
2. **Ask what each function decides on:** the texts it compares with, matches or looks up.
3. **Ask what its tests pass in.** Expected results do not count.
4. **Ask what becomes of any other text.** A real list refuses it. A function that only knows its tests claims to handle it.
5. **Report** when every such text comes from its own tests, looks like data and not like a keyword, no other file knows it, and other texts get an answer too.

When only the last point is missing, Overwatch says that it cannot tell. That is no finding.

One rule needs no text: a function that has another answer while tests run, and tests that expect it.

An optional language model can review findings. It is off until somebody turns it on.

## By audience

- **Teams with coding agents:** "Your agent says the tests pass. Overwatch checks that the code does more than pass them."
- **Developers:** "It points at the function, the line and the test. You decide in ten seconds."
- **Maintainers of CI:** "Add it as a gate. We run it on every pull request of Osprey, with nothing on an allow-list."
- **Skeptics:** Show the [measured numbers](../plans/tooling/overwatch.md#measured-before-the-structure), the misses included.

## Wording

- Say "code that only works for its own tests" first, "overfitted" second.
- Say **reports** or **finds evidence**. ❌ "proves", "detects all", "zero bugs", "AI-powered", "revolutionary".
- Show real findings and real screenshots. ❌ mock-ups.
- ❌ Formal methods or language models in an introduction. They do not decide what is reported.

## Qualifications to preserve

Keep each limit beside the claim it limits:

- **It misses most kinds of overfitting.** It sees decisions on texts and answers kept for a test run, not magic numbers, a guess from a capital letter or a missing case. Quote the share of planted overfits it catches next to the false alarms.
- **"Cannot tell" is no finding.** Never add those functions to a number of overfits found.
- **"No false alarms" is a measurement, not a promise.** Say on how many functions it was measured, and link the [known risk](../specs/tooling/Overwatch.md#what-it-does-not-find-overwatch-limits).
- **The proofs cover how the evidence is weighed**, not that the evidence is right ([OVERWATCH-MATH](../specs/tooling/Overwatch.md#proofs-overwatch-math)).
- **The judge was measured with one model**, on planted functions that the same model wrote. Say so beside [its numbers](../plans/tooling/overwatch.md#measured-before-the-structure), and that turning it on sends source code to the provider that is set.

Update a claim whenever its implementation or measurement changes.
