# Testing Framework

A test file is an ordinary program whose evaluated `test(...)` calls run in
evaluation order (top level is the convention); testing adds no DSL, syntax, or
registration step.

Both flavors lower these calls to the same AST and runtime behavior. A case may
use soft assertions and return `Unit`; an ML case may instead return `Verdict`
(`Pass | Fail | Skip`).

Compiler and language rules are separate from integration tooling. See [Test runner and editor integration](../tooling/TestRunner.md) for the extracted contract.

## The built-ins

**`[TESTING-BUILTINS]`** The type environment, code generator, and C runtime
provide nine functions.

### `test(name: string, body: fn() -> a) -> Unit` — `[TESTING-BUILTIN-TEST]`

Runs `body` as one named test case and prints exactly one TAP result line for
it. Test cases execute inline, in evaluation order, wherever the `test` call is
evaluated. A test passes when no assertion
inside its body fails; assertions are soft — a failing `expect`/`check` marks
the case failed and execution continues, so one case can report several
mismatches.

The body's return type is polymorphic (`fn() -> a`):

- A `Unit` body reports through its `expect` and `check` calls.
- A `Verdict` body (`[TESTING-VERDICT]`) supplies one outcome for `test` to
  report.

The `body` argument must be a zero-parameter function: an inline lambda
(Default `fn() => …`, ML `\() => …`) or the name of a zero-parameter function.
Any other expression is a compile-time codegen error.

Test cases must not nest: a `test` call evaluated while another case is
running does not run its body — it prints a
`# nested test '<name>' skipped …` diagnostic and fails the enclosing case,
without advancing nested-case counters.

### `expect<T>(actual: T, expected: T) -> Unit` — `[TESTING-BUILTIN-EXPECT]`

`expect(5, "5")` is a type error; a bare `T` beside a `Result<T, E>` is its
`Success`. Compares the values with actual first (see
[Equality semantics](#equality-semantics)); on
mismatch, records a failure against the enclosing test case (or the whole run
when used outside `test`) and prints a `#` diagnostic line.

### `check<T>(label: string, expected: T, actual: T) -> Unit` — `[TESTING-BUILTIN-CHECK]`

Takes a short label, then **expected before actual**. Its behavior otherwise
matches `expect`.

### `expectError<T, E>(result: Result<T, E>, payload: E) -> Unit` — `[TESTING-BUILTIN-EXPECT-ERROR]`

Passes when `result` is a `Error` whose payload equals `payload` (see
[Equality semantics](#equality-semantics)). `payload` has the `E` of `result`
([ERR-RESULT](0004-TypeSystem.md#resultt-e--err-result)); any other type is
a compile error. The
`Success` payload is never rendered or loaded, so `T` may be any type, a `Map`
included. `E` is taken from the checked type of `result`, so any expression
is accepted: a call, a name, an inline `if` or a `match`. A mismatch prints `# expect failed: expected Error(<payload>), got Success`
or `got Error(<other payload>)`, and the case fails like `expect`.

Both assertions are valid anywhere an expression is — inside `test` bodies,
in helper functions called from tests, or at the top level of a script.

**`[TESTING-SHADOWING]`** Unlike other runtime built-ins, the testing names
(`test`, `expect`, `expectAll`, `expectTrue`, `expectFalse`, `expectError`, `check`, `checkAll`,
`checkTrue`, and `checkFalse`) are not reserved: a user-defined function or `extern`
declaration with the same name shadows the built-in in both the type
environment and codegen dispatch.

A file that shadows `test` declares no test cases, so the editor surfaces none
either: static discovery (`[TESTING-LIST]`), the test-case hover
(`[TESTING-DOC-HOVER]`), and skip warnings (`[TESTING-SKIP-WARNING]`) all treat
its `test(...)` calls as ordinary calls to the user's own function.
A parameter or `let` named `test` shadows it the same way, inside its own
scope only: a function or lambda with a `test` parameter, or a block with a
`let test`, contributes no cases, while its siblings keep theirs.

### Arithmetic in tests — `[TESTING-ARITH-POLICY]`

A test writes `try` around fallible arithmetic and asserts on the `Result` like any other value, e.g. `expect(try a + b, Success { value: 3 })`. There is no test arithmetic policy: `Arith` is sealed ([ARITH-EFFECT](0037-ArithmeticEffects.md#the-model--arith-effect)).

The same unit holds the GPU `Result` helpers the GPU suites share:
`withBuffer(result, work)` runs `work` on a successful operation's value,
`gpuSatisfies(result, predicate)` tests it, `gpuEquals(result, expected)` and
`gpuLengthIs(result, expected)` compare its value or length, `withIndices(n, work)` runs `work`
on `gpuIota(n)`, `withUpload(values, work)` runs it on `toGpu(values)`, and
`iotaError(n)` names why `gpuIota(n)` failed. `testGpu(name, work)` registers a
case that handles `GpuBackend` and `try`, so a backend abort or host arithmetic
fault fails it ([GPU-KERNEL-FAILURE]); `testGpuCases(cases)` registers each
`{ name, work }`. A failed
operation fails the case with its reason, never a substituted value
([FAILURE-EXPLICIT]). `containsAll(text, parts)` and `containsNone(text, parts)`
state that a rendered transcript holds every part, or none, in one assertion.

## Equality semantics

**`[TESTING-EQUALITY]`** The two operands of an assertion have one inferred
type. Equality is equality of renderings: both sides render as `toString`
renders them ([BUILTIN-PRINT-FORM](../runtime/0012-Built-InFunctions.md#printvalue-printable---unit--builtin-print))
and compare byte for byte, so records, unions, lists and `Result`s compare
whole, at any depth. The diagnostic shows exactly the two rendered values:
`# expect failed: expected Error({ kind: DivideByZero }), got Error({ kind: Overflow })`. A
`Result` operand renders as `Success(<value>)` or `Error(<error>)`
([ERR-RESULT-FORMAT](0004-TypeSystem.md#formatting--err-result-format)), each payload at its own type. Rendering is injective, so two `Result`s render alike only when they are equal, and a bare `T` renders as its `Success`.

A compared operand must be printable
([TYPE-CONSTRAINTS](0004-TypeSystem.md#built-in-constraints--type-constraints)).
A function, `Map`, iterator or runtime handle has no rendering, so asserting
on one is a compile error: `cannot assert on a value with no rendering:
Map<string, int>`. The obligation travels through generic helpers like any
other constraint.

### Boolean assertion shortcuts

```osprey
expectTrue(actual: bool) -> Unit
expectFalse(actual: bool) -> Unit
checkTrue(label: string, actual: bool) -> Unit
checkFalse(label: string, actual: bool) -> Unit
```

`expectTrue(actual)` and `expectFalse(actual)` are compact forms of
`expect(actual, true)` and `expect(actual, false)`. `checkTrue(label, actual)`
and `checkFalse(label, actual)` provide the corresponding labeled forms. They
are soft assertions with the same case state, diagnostics, and exit behavior.

### Grouped assertions — [TESTING-ASSERT-ALL]

```osprey
expectAll(conditions: List<bool>) -> Unit
checkAll(label: string, conditions: List<bool>) -> Unit
```

`expectAll([condition, ...])` and `checkAll(label, [condition, ...])` accept a
non-empty boolean list literal and record every element as an independent soft
assertion. Evaluation continues through the entire list after failures. The
literal-only form keeps dense test tables allocation-free while preserving one
runtime assertion result per condition.

## ML Verdict model

**`[TESTING-VERDICT]`** An ML test case may return `Verdict`; `test` is its
reporting boundary.

`Verdict` is a user-declared union with three states:

```osprey-ml
type Verdict =
    Pass
    Fail
        reason : string
    Skip
        why : string
```

Verdict helpers use these contracts:

- `check (label, expected, actual) -> Verdict` — `Pass` on equality, else
  `Fail` carrying the labeled mismatch. Polymorphic over the compared type
  (int, string, bool) via the same canonical-string equality as the imperative
  built-in.
- `assume cond -> Verdict` — a false condition yields `Skip`; a true condition
  yields `Pass`.
- `andThen first rest -> Verdict` — combines two verdicts; `Pass` yields `rest`,
  while a first `Fail` or `Skip` is retained. Both arguments are evaluated
  before the call.

`test` recognizes the inferred `Verdict` return type and reports exactly one
outcome. `Pass` records no failure, `Fail` fails the case and prints its reason,
and `Skip` emits the TAP `# SKIP` directive.

**`[TESTING-VERDICT-DECLARED]`** The reporting boundary reads the program's own
declaration rather than assuming the field names above. A state may declare no
payload at all, in which case it reports no reason: `type Verdict = Pass | Fail |
Skip` is a valid declaration, a case answering `Skip` prints a bare `# SKIP`
directive with no reason text, and one answering `Fail` fails the case with an
empty reason. The payload field may also be spelled anything — `Skip(because)`
reports identically to `Skip(why)` — because the binder comes from the
declaration, not from the compiler.

Three shapes are rejected at compile time, each named truthfully. The last is
why the reporting boundary reads the declaration rather than trusting it: a
`Verdict` that cannot express failure would otherwise generate a match with no
`Fail` arm, and a suite unable to fail would report green.

| Declaration | Rejection |
| --- | --- |
| A state `test` has no report primitive for, e.g. `… \| Todo(string)` | `` `test` reports only the Pass, Fail and Skip states of `Verdict`; it has no report for `Todo` `` |
| A `Fail` or `Skip` carrying more than one field | `` `Verdict` state `Skip` declares 2 fields; `test` reports a single reason `` |
| A declaration omitting any of the three states, e.g. `type Verdict = Pass` | `` `type Verdict` must declare Pass, Fail and Skip; it is missing Fail, Skip `` |

## TAP output protocol

**`[TESTING-TAP]`** A compiled test binary writes
[TAP](https://testanything.org/)-style lines to stdout, interleaved with any
output the program itself prints:

```
ok 1 - addition works
# check 'difference' failed: expected 2, got 3
not ok 2 - subtraction works
ok 3 - overflow guard # SKIP precondition not met
1..3
# tests=3 passed=1 failed=1 skipped=1
```

- One `ok N - name` / `not ok N - name` line per executed test case, numbered
  from 1 in execution order, printed when the case's body finishes.
- A case whose `Verdict` is `Skip` still prints an `ok` line, suffixed with the
  TAP `# SKIP <why>` directive (`[TESTING-VERDICT]`); it counts as skipped,
  neither passed nor failed. A skip with no reason prints the directive bare —
  `ok 3 - overflow guard # SKIP` — never with a trailing space, so the line
  survives a byte-exact golden comparison.
- Each failing assertion prints one `#` diagnostic line at the moment it
  fails: `# expect failed: expected E, got A`,
  `# check 'label' failed: expected E, got A`, or `# fail: <reason>` for a
  reported `Verdict` `Fail`. Diagnostics for a case therefore appear
  immediately *before* its result line.
- A failing assertion outside any test prints its diagnostic and marks the run
  failed without producing a result line. The summary's `failed` count remains
  the number of failed named cases; the out-of-case failure is reflected in the
  exit code.
- After the program's last statement, the runtime epilogue prints the plan
  `1..N` (N = cases executed) and a `# tests=N passed=P failed=F skipped=S`
  summary, including `1..0` when zero cases execute. The epilogue is emitted
  only for programs that use a
  testing built-in; ordinary programs are unaffected.

## Skipped cases are loud

**`[TESTING-SKIP-WARNING]`** A skipped test is never silent. *Skipped* and
*ignored* mean the same thing here — a case that did not report a real verdict —
and neither is allowed to pass unnoticed. Every front end raises a warning for
it. The warnings change no exit codes and no TAP output (`[TESTING-EXIT]` still
governs pass/fail); they exist so a skip is a visible debt rather than a quiet
hole in coverage.

**`[TESTING-SKIP-REASON]`** A skip must name its reason, and the reason decides
how loudly the skip is reported. A skip that names one is a debt a reader can
weigh — who is blocked, on what, and when it ends — so it is a **Warning**. A
skip that names none is a defect: nobody can weigh a hole in coverage whose
cause was never written down, and nothing distinguishes it from a case somebody
parked and forgot. Every front end reports it at **Error** severity instead, and
`osprey test` fails the suite it appears in.

The rule reads the reason, never the declaration. `Skip("")` and the bare `Skip`
of a `Verdict` whose skip state declares no payload (`[TESTING-VERDICT-DECLARED]`)
are the same case — an empty reason — and both are errors. A case that is merely
absent from its run's TAP is not: a filtered run legitimately prints no line for
it, so there is no reason to demand.

The TAP output is unchanged either way (`[TESTING-TAP]`), and so is the test
binary's own exit code (`[TESTING-EXIT]`): an unexplained skip is still a skip,
not a failed assertion. What changes is the runner's verdict on the suite.

| Reason | Reported as | `osprey test` |
| --- | --- | --- |
| `Skip("blocked on #123")` | Warning | suite may pass |
| `Skip("")`, bare `Skip` | Error | suite fails |
| discovered, absent from the TAP | Warning | suite may pass |

A skip is detectable at two different moments, and the two are not
interchangeable:

| | **Static skip** | **Dynamic skip** |
| --- | --- | --- |
| Shape | the case body's result expression *is* the `Skip` constructor | any other path to `Skip` — `assume`, a helper call, a `match` arm, a named function passed as the body |
| Known | at parse time, with no run | only by running the case |
| Reported by | language server, plus both run reporters | the run reporters |

```mermaid
flowchart LR
  src["test(...) in the editor"] --> lsp["Language server<br/>static analysis"]
  lsp -->|body literally yields Skip| warn1["Warning: test-skipped<br/>source: osprey"]
  src --> run["osprey test / --run"]
  run --> tap["TAP: ok N - name # SKIP reason"]
  tap --> cli["osprey test stderr<br/>warning: test '...' skipped"]
  tap --> vsix["Test Explorer<br/>Warning: test-skipped<br/>source: osprey tests"]
  disc["Discovered but absent from TAP"] --> vsix
```

### The static rule — `[TESTING-SKIP-WARNING-STATIC]`

The language server raises a **Warning** diagnostic (code `test-skipped`,
source `osprey`) spanning the `test` call's own line whenever the case body is
a lambda whose **result expression** is the `Skip` constructor. The result
expression is the lambda body itself, or — when that body is a block — the
block's trailing value, recursively. Both flavors are recognised: Default
`fn() => Skip("why")` and ML `\() => Skip "why"`.

The message is `test '<name>' is skipped: <reason>`. When the reason is the
empty string the diagnostic is an **Error** under the same `test-skipped` code —
one rule reported at two strengths (`[TESTING-SKIP-REASON]`) — and its message
is `test '<name>' is skipped with no reason; every skip must name one`. Reasons
and names are carried verbatim, including quotes and non-ASCII text; the span is
measured in the session's position encoding (`[LSP-ENCODING]`).

These bodies are **not** static skips and must raise no warning, because
whether they skip is a run-time question: a `Pass` or `Fail` result, an
assertion body, a call to a helper that returns `Skip`, or a bare function
reference (`test("n", parked)`).

A file that does not parse reports its syntax error alone (`[LSP-DIAGNOSTICS]`)
and raises no skip warnings; a file that parses but is ill-typed reports its
type errors **and** its skip warnings together. Where a declaration shadows the
`test` built-in (`[TESTING-SHADOWING]`) the file declares no cases at all, so
no warning is raised for any call in it.

### The run rules — `[TESTING-SKIP-WARNING-RUN]`

- **`osprey test`** echoes every TAP `# SKIP` directive to stderr as
  `warning: test '<name>' skipped: <reason>`, one line per skipped case, printed
  after that suite's own output replays. A directive carrying no reason is
  instead `error: test '<name>' skipped with no reason; every skip must name
  one`, and that suite counts as failed in `# suites: X passed, Y failed`
  (`[TESTING-SKIP-REASON]`).
- **The VS Code Test Explorer** publishes a diagnostic (code `test-skipped`,
  source `osprey tests`) spanning the case's `test` line for every case a run
  reports `# SKIP`, reason included, and for every discovered case that never
  appears in its run's TAP at all. It is a Warning, except for a `# SKIP` that
  named no reason, which is an Error (`[TESTING-SKIP-REASON]`) reading
  `Test '<name>' was skipped with no reason; every skip must name one`. The two reasons a case can
  be absent — filtered out, or deleted since discovery — are both ignored
  tests, and its message is `Test '<name>' did not run (skipped/ignored)`.
  A case that runs again clears its own warning, a re-parked case replaces its
  message rather than accumulating a second one, and deleting the file clears
  all of its warnings. The span reaches the end of the `test` line so the
  warning renders as a squiggle and not merely as a Problems-panel row. Every
  run profile reports identically: a coverage run neither drops nor duplicates
  the warnings a plain run raises.

A run that fails to compile has no verdicts at all: it reports a compile error
and raises no skip warnings.

### Directive ambiguity — `[TESTING-TAP-AMBIGUITY]`

A test *name* may itself contain `# SKIP`, which makes a raw TAP line
ambiguous: `ok 1 - name with # SKIP inside it` is both a passing case with an
odd name and a skipped case named `name with`. Two rules resolve it, and both
reporters apply them:

1. The directive is always **last** on the line, so the split is taken from the
   right. A skipped case keeps every earlier `# SKIP` as part of its name.
2. A description that matches a **statically discovered name verbatim**
   (`[TESTING-LIST]`) is that case's whole name, so the case ran and no warning
   is due. Only when no discovered name matches is the directive reading
   believed.

A dynamically-named case whose name contains `# SKIP` cannot be discovered and
therefore cannot be disambiguated; it is reported by the directive reading.

## Exit code

**`[TESTING-EXIT]`** A test binary exits `0` when every executed test case
passed or skipped and no out-of-case assertion failed, else `1`. A `Skip`
verdict is not a failure and does not change the exit code. Compile errors keep
their existing CLI exit codes.

A test binary that exits before its plan exits `1`, whatever status was asked
for: `main` arms a guard before any user code runs, and the guard prints
`# the program exited after N finished tests, before the end of the suite`. The
guard is the first exit handler armed and so the last to run: the ARC leak report
and the coverage file of that run are written before it.

The `osprey test` runner aggregates on top of that. It fails a suite

- whose binary failed;
- that skipped a case without naming a reason (`[TESTING-SKIP-REASON]`);
- that exited `0` with test cases declared or reported and no plan and summary in
  its output, which catches a process that ended without running the guard.

The last two rules read the TAP and leave the binary's own exit code alone.

## Test filtering

**`[TESTING-FILTER]`** The environment variable `OSPREY_TEST_FILTER`, when
set and non-empty, selects exactly the test cases whose name equals its value
(exact string match). Non-matching cases are skipped silently: their bodies
do not run, they produce no TAP line, and they do not advance the numbering.
The filter is the single mechanism behind "run one test" in every front end
(CLI `--filter`, Test Explorer single-test runs).

## File naming convention

**`[TESTING-FILE-CONVENTION]`** The CLI discovers `*.test.osp` (Default), `*.test.ospml` (ML), `*.test.ts` (TypeScript) and opted-in `*.test.py` (Python). A Python suite opts in through its leading Osprey marker or its project manifest. The VS Code Test Explorer discovers those four suffixes (Dart suites run via opted-in `dart_sources` project entries per [Dart Flavor Syntax](0057-DartFlavorSyntax.md)). Python and TypeScript suites opt in through a leading flavor marker or the nearest project manifest. It is a convention, not a
gate — any Osprey program may call the testing built-ins.

## Runtime

**`[TESTING-RUNTIME]`** The runtime owns case state, filtering, TAP output, and
the final exit code. It exposes begin, assert, Verdict report, end, and finalize
operations to generated code.

**`[TESTING-CODEGEN]`** Code generation calls those runtime operations, skips a
filtered body's branch, reports `Verdict` values, and makes `main` return the
runtime's final status whenever a testing built-in is used.

**Fiber constraint.** Test state uses non-atomic process globals. Assertions in
spawned fibers can
interleave TAP lines or miscount; make assertions on the main fiber after
awaiting fiber results.
