# Diagnostics and language gaps

Goal: every compile error lands on the expression that caused it, the checker rejects everything code generation rejects, and the small parser, lexer and collection gaps users hit are closed. This plan orders issues that had no plan; each item is done when its issue's own reproduction passes in every flavor it names and the issue records the commit. Diagnostic wording follows [the error message rules](../../specs/tooling/ErrorMessages.md) and [the language server spec](../../specs/tooling/0020-LanguageServerAndEditors.md).

## 1. Errors land on the right line (showstopper)

[#455](https://github.com/Nimblesite/osprey/issues/455) is the root: 24 of 34 `Expr` variants carry no position, 118 `TypeError::new` sites are unlocated and the language server pins each one to line 1 of the entry file. Fix the root first; its sub-issues are then one-line checks.

- [x] [#455](https://github.com/Nimblesite/osprey/issues/455): a field read resolved by the end-of-program receiver fallback reports its error at the read; it had no line or column (`7fc90f716`). Found by mutating 266 corpus programs (5,981 diagnostics): none is left unlocated.
- [x] [#455](https://github.com/Nimblesite/osprey/issues/455): a gate fails for any unlocated type error: `located_corpus_tests.rs` mutates every Default and ML corpus program (misspelt field, extra argument, number for string) and requires a position on every error (`d33b3008a`).
- [ ] [#829](https://github.com/Nimblesite/osprey/issues/829): arithmetic errors name the form each flavor has (`try` in Default and ML), never `attempt(...)` where it does not exist.
- [ ] [#833](https://github.com/Nimblesite/osprey/issues/833): `uint64` has checked arithmetic and literals, or the message says it is unsupported and what to use.
- [ ] [#455](https://github.com/Nimblesite/osprey/issues/455): every `Expr` variant carries a position and no `TypeError` is built without one. A test fails for any unlocated error. A call is one of the variants without: `fn go(f: (int) -> int) = f(1, 2)` is reported at `go` (`1:3`), not at the call (`1:25`).
- [x] ML flavor: a reserved word written as a record field, type or effect name (`state : string`) is named once at the word; it read "A name is missing here" and cascaded (`7aa5d1948`).
- [x] ML flavor: a reserved word written as a parenthesised parameter (`f (state, x) = x`, six errors) or `state` bound as a value (`state = 3`) is named once at the word (`1dcb4a719`).
- [x] Default flavor: a module keyword used as a name (`let state = 1`) says how to fix it, in the same words as the ML flavor (`2a035a72f`).
- [x] A constructor's unknown, missing or repeated field says how to fix it and lists the fields it takes (`a32e463ef`).
- [x] A record update that assigns a field twice says how to fix it (`87af1b25f`).
- [x] An unknown constructor, as a value or in a pattern, says how to fix it through one shared message (`2a56d42df`).
- [x] A function passed with the wrong number of parameters is reported as a sentence with both counts and a remedy (`7ed8bcd9d`).
- [x] ML flavor: a keyword where a type must stand (`title : mut`) is reported once; after #824 the field loop read it again as a field name and reported four errors (release review of `8c17ec021`, fixed on `release-review-keyword-type`).
- [ ] [#513](https://github.com/Nimblesite/osprey/issues/513): a non-Bool `if` condition on an unannotated parameter is still reported at the call (`5:0` in the issue's program), not at the condition (`3:16`). Since 0.43.0 the message names the condition's line, and an annotated parameter is reported at the condition.
  - [x] A parameter handed on to a function that uses it as a condition: the caller's error names the whole path ("`twice` passes `v` to `sign`, which uses it as a condition on line 2"), not "The types `bool` and `int` do not match" (`pattern/tests_conditions.rs`).
  - [x] A chain of three or more names the function that holds the condition and the first hop: "`outer` passes `w` on to `sign` (through `twice`), which uses it as a condition on line 1". The parameter named is the one written at the call, also where two parameters already share a type. Tested in the default, ML, Python and TypeScript flavors.
  - [x] The same for a written `match flag { true => … false => … }` in the default, ML and Python flavors: "`pick` matches `flag` against `true` or `false` at or after line 1" (a `match` carries no position, so the line is that of the code around it until [#455](https://github.com/Nimblesite/osprey/issues/455) gives it one).
  - [x] A named argument: `sign(n: 5)` named the type as `t8`, and a parameter handed on by name (`sign(n: v)`) lost the path. Both now read as the positional call does (`pattern/tests_conditions.rs`).
  - [ ] A TypeScript arrow function bound to a `const` (`const sign = (n) => n ? 1 : 0; sign(5)`) still gets "The types `bool` and `int` do not match": it is a lambda, not a named function, so nothing records its parameter. A `function` declaration gets the full message.
- [ ] [#402](https://github.com/Nimblesite/osprey/issues/402): the effect-provenance error has a position, and a method chain on an unannotated parameter no longer triggers it.
  - [x] A chain of row-declared methods on an unannotated parameter (`res.status(404).send(text)`) is charged its effects as one call is: the call through a row-declared field answers a value of the record its declaration names (`effect_rows_method_chain_tests.rs`).
  - [ ] The error names the call it cannot prove, not the statement that reaches it.

## 2. The checker and code generation agree

A program that passes `--check` and then fails in code generation is a false negative ([COMPILER-RED-FAILS]).

- [x] [#916](https://github.com/Nimblesite/osprey/issues/916): every builtin works under another name, as an argument and inside a record or list, in every flavor, with the effects and faults of the direct call (`4ed878c1`, `builtin_names`, `builtin_aliases`).
- [x] [#933](https://github.com/Nimblesite/osprey/issues/933): `listAppend`, `listPrepend`, `mapSet` and a map literal store a `Result`, as a list literal and `mapList` already do (`results_in_lists`).
- [x] [#960](https://github.com/Nimblesite/osprey/issues/960): a bare value is refused where the other arguments make a type parameter a `Result`, and wrapped where the type argument is written (`bare_value_at_result_parameter`, `results_in_lists`).
- [x] [#942](https://github.com/Nimblesite/osprey/issues/942): an empty list or map, or a bare `Error`, under a name is of the type each use gives it, through functions, closures, fields and fibers too [TYPE-GENERICS-EMPTY]. Every flavor but Dart, which has no way to spell a `Success`, runs the tests
- [ ] [#574](https://github.com/Nimblesite/osprey/issues/574): the editor reports the 15 code-generation rejections the CLI reports.
- [ ] [#595](https://github.com/Nimblesite/osprey/issues/595): a saturated curried self-call in tail position (`tailed (satSub (n, 1)) acc`) runs as a loop in both flavors, as the tupled form does. Today 3,000,000 steps exhaust the stack.
- [ ] The LSP flags annotations on recursive functions the compiler needs (`Exhibits::applied`). Not reproduced outside osprey-native: a standalone file and a two-namespace project with the same shape compile with every flagged annotation removed; reduce it from the native project next.
- [ ] When the checker generalises a conditional function-value binding (a parameter annotated `s: string` makes `f` polymorphic), codegen still refuses it without a line or column.
- [ ] [#661](https://github.com/Nimblesite/osprey/issues/661): a shared field read from the `Some` binding of an `if`-built `Option` compiles (verified on v0.46.0); the quarantined-field-access message still has no line or column.
- [ ] [#371](https://github.com/Nimblesite/osprey/issues/371): compiler error modes: fastfail by default, all messages on request, yolo only by explicit flag and never in CI.

## 3. Parser, lexer and inference gaps

Sub-issues of the review umbrella [#345](https://github.com/Nimblesite/osprey/issues/345); reproduce each row of the umbrella's table before fixing it.

- [ ] [#465](https://github.com/Nimblesite/osprey/issues/465): float literals with an exponent (`1.0e30`) lex (parked: the lexical spec rejects them; both flavors refuse by name as of v0.46.0 [LEX-NUMBER-EXPONENT]).
- [ ] [#464](https://github.com/Nimblesite/osprey/issues/464): a multi-line `match` parses as a lambda body (parked: [FLAVOR-ML-LAYOUT] suppresses layout in brackets; refused once as of v0.46.0 [FLAVOR-ML-MATCH-IN-BRACKETS]).
- [ ] [#647](https://github.com/Nimblesite/osprey/issues/647): a multi-line `match` inside parentheses parses (parked with #464; refused once as of v0.46.0 [FLAVOR-ML-MATCH-IN-BRACKETS]).
- [ ] [#650](https://github.com/Nimblesite/osprey/issues/650): `"\$5"` keeps its backslash. [LEX-STRING-LITERAL] preserves unknown escapes, so either `\$` becomes an escape or it is refused: a spec decision.
- [ ] [#648](https://github.com/Nimblesite/osprey/issues/648): `?:` on an `Option` (a feature: [PATTERN-RESULT-DEFAULT] takes only a `Result`; single non-cascading diagnostic shipped in v0.46.0).
- [ ] [#433](https://github.com/Nimblesite/osprey/issues/433): Python flavor: a name assigned in both branches of an `if` can be read after it.
- [ ] [#345](https://github.com/Nimblesite/osprey/issues/345): the remaining rows of the umbrella's table, each reproduced or struck out.
  - [ ] A function an operation returns, called in a function the handler runs (`let f = perform Src.read(); f(4)` inside `useIt`), is refused with "a function value is called whose effects cannot be tracked", under a lexical `handle` and a handler value alike. Cause: `effect_rows/calls.rs` marks the call `unresolved_dynamic_call` because the value only carries `performed: [requirement]`; the summary needs a deferred "call the answer of this requirement" that the handler's `handler_returns` resolves when it projects the invocation.

## 4. Collections

Umbrella [#66](https://github.com/Nimblesite/osprey/issues/66). [#65](https://github.com/Nimblesite/osprey/issues/65) blocks [#64](https://github.com/Nimblesite/osprey/issues/64). New surface here waits for the user to lift stabilization mode; #65 and the follow-ups in #66 harden what exists.

- [ ] [#65](https://github.com/Nimblesite/osprey/issues/65): list and map literals lower to the runtime builders.
- [ ] [#66](https://github.com/Nimblesite/osprey/issues/66): sanitizer CI, benchmarks, extra builtins and negative tests.
- [ ] [#64](https://github.com/Nimblesite/osprey/issues/64): stream fusion over List and Map sources (after #65).
- [ ] [#62](https://github.com/Nimblesite/osprey/issues/62): pattern matching on List and Map.
- [ ] [#63](https://github.com/Nimblesite/osprey/issues/63): list comprehensions.
- [ ] [#286](https://github.com/Nimblesite/osprey/issues/286): derive changed signal identities from static `Signal` handler values.
