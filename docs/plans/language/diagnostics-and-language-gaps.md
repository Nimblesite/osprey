# Diagnostics and language gaps

Goal: every compile error lands on the expression that caused it, the checker rejects everything code generation rejects, and the small parser, lexer and collection gaps users hit are closed. This plan orders issues that had no plan; each item is done when its issue's own reproduction passes in every flavor it names and the issue records the commit. Diagnostic wording follows AGENTS.md's rules and [the language server spec](../../specs/tooling/0020-LanguageServerAndEditors.md).

## 1. Errors land on the right line (showstopper)

[#455](https://github.com/Nimblesite/osprey/issues/455) is the root: 24 of 34 `Expr` variants carry no position, 118 `TypeError::new` sites are unlocated and the language server pins each one to line 1 of the entry file. Fix the root first; its sub-issues are then one-line checks.

- [ ] [#455](https://github.com/Nimblesite/osprey/issues/455): every `Expr` variant carries a position and no `TypeError` is built without one. A test fails for any unlocated error.
- [ ] [#513](https://github.com/Nimblesite/osprey/issues/513): a non-Bool `if` condition on an unannotated parameter is still reported at the call (`5:0` in the issue's program), not at the condition (`3:16`). Since 0.43.0 the message names the condition's line, and an annotated parameter is reported at the condition.
- [ ] [#402](https://github.com/Nimblesite/osprey/issues/402): the effect-provenance error has a position, and a method chain on an unannotated parameter no longer triggers it.

## 2. The checker and code generation agree

A program that passes `--check` and then fails in code generation is a false negative ([COMPILER-RED-FAILS]).

- [ ] [#574](https://github.com/Nimblesite/osprey/issues/574): the editor reports the 15 code-generation rejections the CLI reports.
- [ ] [#595](https://github.com/Nimblesite/osprey/issues/595): a saturated curried self-call in tail position (`tailed (satSub (n, 1)) acc`) runs as a loop in both flavors, as the tupled form does. Today 3,000,000 steps exhaust the stack.
- [x] [#669](https://github.com/Nimblesite/osprey/issues/669): an inline generic constructor (`Some { value: Dark }`) is typed by its fields, so it renders and compares by name instead of as a heap word.
- [ ] [#694](https://github.com/Nimblesite/osprey/issues/694): the CLI and the LSP report the same redundant annotations.
  - [x] A source reached through `source_roots` whose enclosing `osprey.toml` does not list it is checked by the project that reaches it ([ANALYZER-PERF-ROOTS]).
  - [ ] The LSP flags annotations on recursive functions the compiler needs (`Exhibits::applied`). Not reproduced outside osprey-native: a standalone file and a two-namespace project with the same shape compile with every flagged annotation removed; reduce it from the native project next.
- [ ] [#670](https://github.com/Nimblesite/osprey/issues/670): a generic function a conditional selects as a value (`f = if flag => id else id`).
  - [x] Specialised at the binding's checked type when that type is concrete.
  - [ ] When the checker generalises the binding (a parameter annotated `s: string` makes `f` polymorphic), it is still refused; the refusal also has no line or column.
- [ ] [#661](https://github.com/Nimblesite/osprey/issues/661): a shared field read from the `Some` binding of an `if`-built `Option` compiles (pinned with #669's fix); the quarantined-field-access message still has no line or column.
- [x] [#631](https://github.com/Nimblesite/osprey/issues/631): a `List` inside the `Result` an effect operation answers keeps its owner, so `length` and indexing read the list, not its pointer as a string.
- [ ] [#371](https://github.com/Nimblesite/osprey/issues/371): compiler error modes: fastfail by default, all messages on request, yolo only by explicit flag and never in CI.

## 3. Parser, lexer and inference gaps

Sub-issues of the review umbrella [#345](https://github.com/Nimblesite/osprey/issues/345); reproduce each row of the umbrella's table before fixing it.

- [ ] [#465](https://github.com/Nimblesite/osprey/issues/465): float literals with an exponent (`1.0e30`) lex (parked: the lexical spec rejects them).
  - [x] Until then both flavors refuse the literal by name instead of `e30` is not defined ([LEX-NUMBER-EXPONENT]).
- [ ] [#464](https://github.com/Nimblesite/osprey/issues/464): a multi-line `match` parses as a lambda body (parked: [FLAVOR-ML-LAYOUT] suppresses layout in brackets).
  - [x] Until then the bracketed `match` is refused once, by name, and parsing resumes after the bracket ([FLAVOR-ML-MATCH-IN-BRACKETS]).
- [ ] [#647](https://github.com/Nimblesite/osprey/issues/647): a multi-line `match` inside parentheses parses (parked with #464).
  - [x] Until then it is refused once at the `match` (fc7a9f701, [FLAVOR-ML-MATCH-IN-BRACKETS]).
- [x] [#643](https://github.com/Nimblesite/osprey/issues/643): a `mut` cell named by a keyword (`mut state = 0`) is reported once at the name (0b96cecef, [FLAVOR-ML-BIND]).
- [ ] [#650](https://github.com/Nimblesite/osprey/issues/650): `"\$5"` keeps its backslash. [LEX-STRING-LITERAL] preserves unknown escapes, so either `\$` becomes an escape or it is refused: a spec decision.
- [ ] [#652](https://github.com/Nimblesite/osprey/issues/652): ML: a single typed lambda parameter needs parentheses (`\p : P =>`; accepting it is a surface decision).
  - [x] Until then it is refused once at the `:` with the parenthesised spelling ([FLAVOR-ML-LAMBDA-TYPED-PARAM]).
- [ ] [#648](https://github.com/Nimblesite/osprey/issues/648): `?:` on an `Option` (a feature: [PATTERN-RESULT-DEFAULT] takes only a `Result`). Its message now says what to do.
  - [x] It is reported once: the desugared match's arm mismatch and `Option` exhaustiveness errors no longer cascade from it.
- [x] [#649](https://github.com/Nimblesite/osprey/issues/649): ML: a record update on a field (`one.inner(gap = 4)`) parses; the parser binds the field to a fresh name (668f82c0b, [FLAVOR-ML-RECORD-UPDATE-FIELD]).
- [ ] [#433](https://github.com/Nimblesite/osprey/issues/433): Python flavor: a name assigned in both branches of an `if` can be read after it.
- [ ] [#345](https://github.com/Nimblesite/osprey/issues/345): the remaining rows of the umbrella's table, each reproduced or struck out.
  - [x] LSP test-shadow detection: a parameter or `let` named `test` shadows the built-in in its scope, so no phantom editor tests ([TESTING-SHADOWING]).
  - [x] Nested constructor patterns (`P(X(n))`) work on HEAD; struck out.
  - [x] `Result` values in lists work on HEAD; maps and channels are still refused by name (a feature).
  - [ ] A function an operation returns, called in a function the handler runs (`let f = perform Src.read(); f(4)` inside `useIt`), is refused with "a function value is called whose effects cannot be tracked", under a lexical `handle` and a handler value alike. Cause: `effect_rows/calls.rs` marks the call `unresolved_dynamic_call` because the value only carries `performed: [requirement]`; the summary needs a deferred "call the answer of this requirement" that the handler's `handler_returns` resolves when it projects the invocation.

## 4. Collections

Umbrella [#66](https://github.com/Nimblesite/osprey/issues/66). [#65](https://github.com/Nimblesite/osprey/issues/65) blocks [#64](https://github.com/Nimblesite/osprey/issues/64). New surface here waits for the user to lift stabilization mode; #65 and the follow-ups in #66 harden what exists.

- [ ] [#65](https://github.com/Nimblesite/osprey/issues/65): list and map literals lower to the runtime builders.
- [ ] [#66](https://github.com/Nimblesite/osprey/issues/66): sanitizer CI, benchmarks, extra builtins and negative tests.
- [ ] [#64](https://github.com/Nimblesite/osprey/issues/64): stream fusion over List and Map sources (after #65).
- [ ] [#62](https://github.com/Nimblesite/osprey/issues/62): pattern matching on List and Map.
- [ ] [#63](https://github.com/Nimblesite/osprey/issues/63): list comprehensions.
- [ ] [#286](https://github.com/Nimblesite/osprey/issues/286): derive changed signal identities from static `Signal` handler values.
