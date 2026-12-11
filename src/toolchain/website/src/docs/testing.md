---
layout: page
video: testing
permalink: /docs/testing/
eleventyComputed:
  title: "{{ (video | video).name }}"
description: "Write tests as ordinary Osprey code, swap real services for test handlers, run them with osprey test, filter one case, and measure line coverage on the command line or in VS Code."
tags: [testing, algebraic-effects, coverage, vscode, video, tutorials]
---

> **Error model.** These examples run on the shipped compiler, which spells a failure `Error { message }` and gives `Arith` per-region policies. The [target error model](/spec/0004-typesystem/) spells it `Failure { error }` and seals `Arith` behind [`try`](/spec/0037-arithmeticeffects/) ([status](/status/)). Renaming `Error` to `Failure` changes no `match` result ([`port_preserves_match`](https://github.com/Nimblesite/osprey/blob/main/docs/research/error-model-evidence/SpecConsistencyProofs.lean)).

**A test runs your real code with fake services.** Code that charges a card, writes a file or calls an API asks for it through an [effect](/docs/effects/). Production answers with a handler that does the real thing; a test answers with whatever the case needs: an approval, a decline, a full disk. No mocking library, no dependency injection, no test-only interface.

Tests are ordinary Osprey: `test(name, body)` runs a case and `expect(actual, expected)` checks a value. `osprey test` builds and runs them natively and prints the results.

{% videoPlayer video %}

## The code under test

A checkout charges a card through a `Payments` effect. It does not know which bank, or whether there is one:

```osprey
{{ testingExample.source | safe }}
```

## The tests

Each test installs its own `Payments` handler, then calls the real `checkout`:

```osprey
{{ testingExample.tests | safe }}
```

- **Stubs** give canned answers: `approved` always approves and `declined` always declines.
- **Spies** record what the code asked for: the third test counts charges and checks there were none.
- **Failure injection** is a stub that returns `Error`. Every failure path is one handler away.

`exactly` makes integer arithmetic in a test fail the case on overflow instead of wrapping, so a test cannot pass on a wrong number.

## Run them

The tests live beside the code in their own project. Its `osprey.toml` adds the code's folder as a source root:

```toml
{{ testingExample.manifest | safe }}
```

```sh
osprey test src/osprey/examples/testing/tests
```

```text
ok 1 - an approved card gets a receipt
ok 2 - a declined card says why
ok 3 - an empty order never reaches the bank
1..3
# tests=3 passed=3 failed=0 skipped=0
# suites: 1 passed, 0 failed
```

The output is [TAP](https://testanything.org/); any failure exits with status 1. A directory without `osprey.toml` is searched for `*.test.osp`, `*.test.ospml`, `*.test.py` and `*.test.ts` files, one per [flavor](/docs/flavors/).

## A failing test

Change `cents <= 0` to `cents < 0` in `checkout`, and an empty order reaches the bank. The spy catches it:

```text
ok 1 - an approved card gets a receipt
ok 2 - a declined card says why
# expect failed: expected nothing to pay, got paid, receipt r-42
# expect failed: expected 0, got 1
not ok 3 - an empty order never reaches the bank
1..3
# tests=3 passed=2 failed=1 skipped=0
# suites: 0 passed, 1 failed
```

Assertions are soft: the case carries on, so you see every mismatch at once.

## One case, and coverage

Run a single case by name with `--filter`:

```sh
osprey test src/osprey/examples/testing/tests --filter "a declined card says why"
```

Add `--coverage` to see which lines ran:

```text
# coverage: 100.0% (5/5 lines) …/src/checkout.osp
# coverage: 84.6% (11/13 lines) …/tests/checkout.test.osp
# coverage total: 88.9% (16/18 lines)
```

The two uncovered lines are the spy's charge arm: the bank was never called. `--coverage-json <path>` writes the report for CI.

## In VS Code

The [Osprey extension](/docs/installation/) lists every test file and case in the Testing view. Run or debug one case, a file or all of them; breakpoints inside a test stop. **Run with Coverage** shades covered and uncovered lines in the editor. A failed case shows each `expect` failure, with the expected and actual values, at that test.

## Assertions

| Assertion | Passes when |
| --- | --- |
| `expect(actual, expected)` | the two values are equal |
| `check(label, expected, actual)` | the same, with a label in the failure message |
| `expectTrue(x)`, `expectFalse(x)` | `x` is `true`, or `false` |
| `expectAll([a, b, …])`, `checkAll(label, [a, b, …])` | every condition holds; each is reported separately |
| `expectError(result, payload)` | `result` is an `Error` carrying `payload` |

Values compare whole: records, unions, lists and `Result`s at any depth. Comparing values of different types is a compile error, so `expect(5, "5")` never builds.

[Hunt for bugs](/docs/hunt/) searches for crashing inputs; [formal verification](/docs/proofs/formal-verification/) proves a property for every input. The [testing specification](/spec/0027-testingframework/) has the full contract.

## Transcript

{% videoTranscript video %}
