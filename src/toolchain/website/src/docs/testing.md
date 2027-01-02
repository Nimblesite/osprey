---
mlTwins: manual
layout: page
video: testing
permalink: /docs/testing/
eleventyComputed:
  title: "{{ (video | video).name }}"
description: "Write tests in Osprey with test and expect, run them in VS Code's Test Explorer or the browser Playground, measure line coverage, and isolate external services with effect handlers when needed."
tags: [testing, coverage, vscode, playground, algebraic-effects, video, tutorials]
---

{% from "native-capture.njk" import capture %}

Tests in Osprey are ordinary Osprey files: no test framework to install and no separate syntax to learn. Call `test(name, body)` to declare a case and `expect(actual, expected)` to check a value. Run them natively with `osprey test`, in VS Code's Testing view, or straight in the [Playground](/playground/).

## Write your first tests

Save a file ending in `.test.osp` (or `.test.ospml`, `.test.py`, `.test.ts`) with the functions you want to check and your `test` calls:

```osprey
{{ testingExample.basic | safe }}
```

In ML flavor (`shipping.test.ospml`):

```osprey-ml
{{ testingExample.basicMl | safe }}
```

Run it with `osprey test`:

```sh
osprey test shipping.test.osp
```

```text
ok 1 - orders of 5000 cents or more ship free
ok 2 - smaller orders pay flat-rate shipping
ok 3 - negative totals return an error
1..3
# tests=3 passed=3 failed=0 skipped=0
# suites: 1 passed, 0 failed
```

The output is standard [TAP](https://testanything.org/); any failure exits with status 1. Assertions are soft, so a failing case keeps going and reports every mismatch in one run.

- **`expect(actual, expected)`** checks equality across records, unions, lists and `Result`s at any depth. Comparing different types is a compile error, so `expect(5, "5")` never builds.
- **`expectError(result, payload)`** checks that a `Result` failed with the expected error payload.
- **Standalone files or projects:** point `osprey test` at one file, a directory (searched for `*.test.osp`, `*.test.ospml`, `*.test.ts`, and `*.test.py` files starting with `# osprey: flavor=python`), or a test project with an `osprey.toml`.

## Try tests in the Playground

You can edit and run Osprey tests in your browser with nothing installed:

- **[Run `shipping.test.osp` in the Playground]({{ testingExample.basicPlayground }})** (Default flavor) — or **[open the ML version]({{ testingExample.basicMlPlayground }})** and press **Run**.
- Break the flat-rate branch (change `795` to `995`) and press **Run** again to see the TAP failure line.
- For a larger test suite across all four Playground syntaxes (ML, Dart, Default and Python), open the **[Playground](/playground/)** and choose **Test with fakes** in the examples bar.

## Test Explorer in VS Code

Install the [Osprey VS Code extension](/docs/installation/) to discover, run, debug and measure coverage for every test file in your workspace. Open the **Testing** view (beaker icon) to see each file and case, click the play button in the tree or editor gutter to run one case or the whole suite, and set breakpoints inside tests to debug them.

{{ capture("/assets/images/guides/testing-vscode-explorer.png", "VS Code Testing view listing shipping.test.osp with three passing Osprey test cases and green checkmarks in both the sidebar tree and editor gutter.", "The Testing view discovers every test file and case, with pass and run controls in the sidebar and editor gutter.", 1440, 810) }}

When an assertion fails, VS Code marks the case red in the Testing view and shows the expected and actual values inline at the failing test:

{{ capture("/assets/images/guides/testing-vscode-failure.png", "VS Code Testing view with a failing test in shipping.test.osp and an inline failure message in the editor showing expected 795, got 995.", "A failing case shows each mismatch inline beside the test.", 1440, 810) }}

Choose **Run Tests with Coverage** to shade covered and uncovered lines in the editor and view per-file percentages in the **Test Coverage** panel:

{{ capture("/assets/images/guides/testing-vscode-coverage.png", "VS Code Testing view and Test Coverage panel after Run Tests with Coverage on shipping.test.osp, showing 100% line coverage and green coverage bars in the editor gutter.", "Run Tests with Coverage reports per-file line percentages and marks executed lines in the editor.", 1440, 810) }}

## Assertions

| Assertion | Passes when |
| --- | --- |
| `expect(actual, expected)` | the two values are equal |
| `check(label, expected, actual)` | the same, with a label in the failure message |
| `expectTrue(x)`, `expectFalse(x)` | `x` is `true`, or `false` |
| `expectAll([a, b, …])`, `checkAll(label, [a, b, …])` | every condition holds; each is reported separately |
| `expectError(result, payload)` | `result` is an `Error` carrying `payload` |

Write `try` around fallible integer arithmetic in tests and check the `Result` directly (or use `try { … } ?: expectTrue(false)`), so an overflow fails the case instead of silently wrapping.

## Filter one case and measure coverage

Run a single case by name with `--filter`:

```sh
osprey test shipping.test.osp --filter "smaller orders pay flat-rate shipping"
```

Add `--coverage` to print per-file line coverage, or `--coverage-json <path>` to emit a report for CI:

```sh
osprey test shipping.test.osp --coverage
```

## When fakes are a necessary evil

Prefer testing real code against real dependencies whenever you can. Fakes can drift from the real service and hide integration bugs, so reach for them last, not first.

Sometimes, though, hitting the real dependency in a test suite is impractical or destructive: charging a real credit card on every CI run, filling up a real disk to test rollback, or forcing a payment provider to decline on demand. In those cases, a fake is a necessary evil.

When you do have to isolate an external service, Osprey's typed [effects](/docs/effects/) keep the ceremony small. Code asks for the external call through an `effect`; production installs the real handler, and the test installs a stub, spy or failure handler for just that case — with no mocking library, no dependency injection container and no test-only interface. The video below walks through a complete payment-checkout example from the repository.

{% videoPlayer video %}

### The code under test

A checkout charges a card through a `Payments` effect. It does not know which bank answers, or whether there is one:

```osprey
{{ testingExample.source | safe }}
```

### The tests

Each test installs its own `Payments` handler, then calls the real `checkout`:

```osprey
{{ testingExample.tests | safe }}
```

- **Stubs** return canned answers: `approved` always approves and `declined` always declines.
- **Spies** record what the code asked for: the third test counts charges and asserts there were none.
- **Error injection** is a stub that returns `Error`, so every failure path is one handler away.

Wrapping the spy body in `try { … } ?: expectTrue(false)` turns any integer overflow on `charges + 1` into a test failure.

### Run the project suite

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

Change `cents <= 0` to `cents < 0` in `checkout`, and an empty order reaches the bank. The spy catches both mismatches at once:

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

Filter one case or measure coverage across the project:

```sh
osprey test src/osprey/examples/testing/tests --filter "a declined card says why"
osprey test src/osprey/examples/testing/tests --coverage
```

```text
# coverage: 100.0% (5/5 lines) …/src/checkout.osp
# coverage: 85.7% (12/14 lines) …/tests/checkout.test.osp
# coverage total: 89.5% (17/19 lines)
```

The two uncovered lines are the spy's `charge` arm: the bank was never called.

[Error handling](/docs/error-handling/) covers the `Error` / `try` model. [Guarantees](/docs/guarantees/) hold test handlers to their promises; [hunt for bugs](/docs/hunt/) finds crashing inputs; [formal verification](/docs/proofs/formal-verification/) goes beyond tests. See the [testing specification](/spec/0027-testingframework/).

## Transcript

{% videoTranscript video %}
