# Diagnostics and language gaps

Goal: every compile error lands on the expression that caused it, the checker rejects everything code generation rejects, and the small parser, lexer and collection gaps users hit are closed. This plan orders issues that had no plan; each item is done when its issue's own reproduction passes in every flavor it names and the issue records the commit. Diagnostic wording follows AGENTS.md's rules and [the language server spec](../../specs/tooling/0020-LanguageServerAndEditors.md).

## 1. Errors land on the right line (showstopper)

[#455](https://github.com/Nimblesite/osprey/issues/455) is the root: 24 of 34 `Expr` variants carry no position, 118 `TypeError::new` sites are unlocated and the language server pins each one to line 1 of the entry file. Fix the root first; its sub-issues are then one-line checks.

- [ ] [#455](https://github.com/Nimblesite/osprey/issues/455): every `Expr` variant carries a position and no `TypeError` is built without one. A test fails for any unlocated error.
- [x] `a9f44fc4c` [#513](https://github.com/Nimblesite/osprey/issues/513): a non-Bool `if` condition reports the condition's line (also in [the conditionals plan](patterns-conditionals-and-flat-binding.md#ml-conditionals-and-boolean-matches-flavor-ml-if)).
- [x] [#592](https://github.com/Nimblesite/osprey/issues/592): naming a recursive function as the callback of its own `mapList`, `filterList` or `foldList` compiles. Codegen expanded the callback inside itself without end; it now takes the ordinary call route, which specialises the recursion once (`recursive_callbacks.test.osp` and `.ospml`, GC and ARC).
- [ ] [#402](https://github.com/Nimblesite/osprey/issues/402): the effect-provenance error has a position, and a method chain on an unannotated parameter no longer triggers it.
- [x] `df84a8e14` [#496](https://github.com/Nimblesite/osprey/issues/496): a `match` whose arms ML layout drops inside `${…}` is reported at its position.

## 2. The checker and code generation agree

A program that passes `--check` and then fails in code generation is a false negative ([COMPILER-RED-FAILS]).

- [ ] [#574](https://github.com/Nimblesite/osprey/issues/574): the editor reports the 15 code-generation rejections the CLI reports.
- [x] [#574](https://github.com/Nimblesite/osprey/issues/574): the `listContains` equality error is reported at its statement in the CLI and the editor, in both flavors (`here_use` in `comparison.rs`); known gaps 17 → 15.
- [x] `de688fab0` [#201](https://github.com/Nimblesite/osprey/issues/201): `genfn`'s dead re-entry guard removed after curried mutual recursion declines spine inlining like direct self-recursion and specializes via `monofn` (failing closed via `monofn::unresolved` when return type is uninferred).
- [ ] [#595](https://github.com/Nimblesite/osprey/issues/595): a saturated curried self-call in tail position (`tailed (satSub (n, 1)) acc`) runs as a loop in both flavors, as the tupled form does. Today 3,000,000 steps exhaust the stack.
- [ ] [#371](https://github.com/Nimblesite/osprey/issues/371): compiler error modes: fastfail by default, all messages on request, yolo only by explicit flag and never in CI.

## 3. Parser, lexer and inference gaps

Sub-issues of the review umbrella [#345](https://github.com/Nimblesite/osprey/issues/345); reproduce each row of the umbrella's table before fixing it.

- [ ] [#465](https://github.com/Nimblesite/osprey/issues/465): float literals with an exponent (`1.0e30`) lex.
- [ ] [#464](https://github.com/Nimblesite/osprey/issues/464): a multi-line `match` parses as a lambda body.
- [x] `5be4bdcd0` / `870047d50` [#530](https://github.com/Nimblesite/osprey/issues/530): Default `if` branches accept `let` (item in [the conditionals plan](patterns-conditionals-and-flat-binding.md#ml-conditionals-and-boolean-matches-flavor-ml-if)).
- [ ] [#433](https://github.com/Nimblesite/osprey/issues/433): Python flavor: a name assigned in both branches of an `if` can be read after it.
- [ ] [#345](https://github.com/Nimblesite/osprey/issues/345): the remaining rows of the umbrella's table, each reproduced or struck out.

## 4. Collections

Umbrella [#66](https://github.com/Nimblesite/osprey/issues/66). [#65](https://github.com/Nimblesite/osprey/issues/65) blocks [#64](https://github.com/Nimblesite/osprey/issues/64). New surface here waits for the user to lift stabilization mode; #65 and the follow-ups in #66 harden what exists.

- [ ] [#65](https://github.com/Nimblesite/osprey/issues/65): list and map literals lower to the runtime builders.
- [ ] [#66](https://github.com/Nimblesite/osprey/issues/66): sanitizer CI, benchmarks, extra builtins and negative tests.
- [ ] [#64](https://github.com/Nimblesite/osprey/issues/64): stream fusion over List and Map sources (after #65).
- [ ] [#62](https://github.com/Nimblesite/osprey/issues/62): pattern matching on List and Map.
- [ ] [#63](https://github.com/Nimblesite/osprey/issues/63): list comprehensions.
- [ ] [#286](https://github.com/Nimblesite/osprey/issues/286): derive changed signal identities from static `Signal` handler values.
