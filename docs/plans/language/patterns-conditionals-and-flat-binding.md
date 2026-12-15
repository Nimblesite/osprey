# Patterns, conditionals and flat binding

**Open issues:** [#530](https://github.com/Nimblesite/osprey/issues/530) Default `if` branches reject `let` · [#464](https://github.com/Nimblesite/osprey/issues/464) multi-line `match` as a lambda body does not parse · [#496](https://github.com/Nimblesite/osprey/issues/496) ML layout drops `match` arms inside `${…}` · [#62](https://github.com/Nimblesite/osprey/issues/62) pattern matching on List and Map

Three small language plans finish here: or-patterns with `min` / `max`, the leftovers of ML conditionals ([FLAVOR-ML-IF](../../specs/language/0024-MLFlavorSyntax.md#conditionals)), and flat `use` binding with the nesting lint.

## Or-patterns and `min` / `max`

Two language gaps close here: a `match` giving several patterns one body ([PATTERN-OR](../../specs/language/0007-PatternMatching.md#or-patterns--pattern-or)) and the `min` and `max` builtins ([BUILTIN-MIN-MAX](../../specs/runtime/0012-Built-InFunctions.md)). Or-patterns are implemented in every flavor, the checker and every backend; `min` and `max` are registered, documented, lowered and covered by the numeric corpus. What remains is the or-pattern tooling, the `min`/`max` diagnostic, folding, `float32`/`float16`, shadowing, GPU, Python and rejection coverage, and the source sweep.

Tick an item only with a corpus regression that passes under GC, ARC and wasm32. Expand existing suites; add no new test file. The rules themselves are [PATTERN-OR-*] in the pattern-matching spec and [BUILTIN-MIN-MAX-*] in the built-ins spec.

### Or-patterns: tooling

- [ ] Formatter (`src/toolchain/crates/osprey-fmt`): one space each side of `|`; an or-pattern too long for the line breaks before each `|`.
- [ ] LSP (`src/toolchain/crates/osprey-lsp`): rename on a binder that appears in every alternative acts on all of its occurrences; the server has no rename request yet (go-to-definition, references and hover cover every alternative and the body). Check: a language-server test applies rename and asserts every occurrence changes.
- [ ] Flavor conversion ([the Python plan](../flavors/python-flavor-interop-and-flavor-conversion.md)): an or-pattern converts between all four spellings and back without change. Check: conversion tests in both directions for an arm-level and a nested or-pattern.
- [ ] Symbolic execution (the symbolic bug hunting section of [the memory safety plan](../safety/memory-safety-and-compile-time-ownership.md#symbolic-bug-hunting)) explores each alternative as its own path. Check: a `src/osprey/tests/hunt/` program with an or-pattern lists one finding path per alternative.
- [ ] Debugger and profiler line tables point at the alternative that matched. Check: a paused step and a profile frame report the matched alternative's line.

### `min` and `max`: specs

- [x] `d87018ac3` / `f4ac5afd3` TypeScript: say whether `Math.min` and `Math.max` with two arguments lower to the builtins, in [FLAVOR-TS-EXPRESSIONS](../../specs/language/0054-TypeScriptFlavorSyntax.md) (pinned across Default/ML/TS twins on GC, ARC, ownership and wasm32).

### `min` and `max`: checker and backends

- [ ] A mixed call is rejected naming the function and both types: "`min` needs two values of one numeric type: got int and float" [BUILTIN-MIN-MAX-TYPE]. Check: `src/osprey/examples/failscompilation/ml_sized_mixed_width.ospo` pins that wording (its golden shows the generic unification error today).
- [ ] Constant folding of two literal arguments, NaN and signed zeros included [ARITH-EFFECT-CONST].
- [ ] GPU (`src/toolchain/crates/osprey-codegen/src/gpu_device/numeric.rs`): a kernel may call or name both; WGSL `min` and `max` leave NaN undefined, so the device form selects explicitly and the device result equals the host's [BUILTIN-MIN-MAX-VALUE].
- [ ] Python frontend: `min(a, b)` and `max(a, b)` resolve to the builtins unless shadowed; one argument, three arguments, `key=` and `default=` are rejected with a diagnostic naming the two-argument form.

### `min` and `max`: tests

- [x] `d87018ac3` The `float32` and `float16` rows of the [BUILTIN-MIN-MAX-FLOAT] table in `src/osprey/tests/regressions/basics/math/math_builtins.test.*`: NaN on either side, `-0.0` with `0.0` in both orders through `float32Bits` and `float16Bits`, and both infinities.
- [x] `d87018ac3` Function values: an alias, a stored and a returned `min`, and `min` passed as a callback (`applyExtremum(min, 7, 1)`, `foldList([4, 9, 2], 0, max)` and `mapList` lambda covered in both Default and ML twins).
- [x] `9a986f3cc` Shadowing: a top-level `fn min`, a module member `max` and an `extern` each win over the builtin [BUILTIN-MIN-MAX-SHADOWING] (`comprehensive_math.test.*`, `module_boundary.test.*`, `lowering_1.rs`).
- [ ] `kernel_frontier` twins: `gpuMap` and `gpuFold` with `min` and `max`, host and device, NaN included.
- [x] `0ac33a064` `src/osprey/examples/failscompilation/`: `min` on a `string`, on a `Result`, with one argument and with three arguments (`min_max_rejected.ospo` and `ml_min_max_rejected.ospo`; int with float and two integer widths are already rejected by `ml_sized_mixed_width.ospo`).

### `min` and `max`: use it

Each hand-written copy is deleted in the same change that uses the builtin.

- [x] `d87018ac3` `src/osprey/examples/statefulhttp/tui.osp`: write `clamp` as `max(0, min(x, max(0, dec(hi))))` (`src/osprey/packages/manager/core/src/arithmetic.osp` moved out to `Nimblesite/osprey-packages`).
- [ ] `src/osprey/packages/numpy/src/ndarray.py`: `np.min` and `np.max` stay as shadowing module members; their element reductions (`MAX_OP` and `MIN_OP`) use the builtins.
- [ ] Sweep `src/osprey/` for `if a < b { a } else { b }` and its `match` form; replace each with the builtin.

### Gate

- [ ] No spec carries a "not implemented" status for either construct; the corpus and the Clean Architecture sample pass under GC, ARC and wasm32 with identical output; `make ci` is green and `src/osprey/tests/coverage-thresholds.json` has not gone down.

## ML conditionals and Boolean matches [FLAVOR-ML-IF]

`if … => … else …` shipped in the ML flavor; the spec holds its syntax and desugaring. What remains is two shared `if` bugs, the `bool-match` warning and the UCS extension (Cheng & Parreaux, *The Ultimate Conditional Syntax*, OOPSLA 2024, [doi:10.1145/3689746](https://doi.org/10.1145/3689746)).

`match c` with exactly the arms `true` and `false` gets the warning `bool-match`: "This match only
tests a Boolean. Write `if … => … else …` instead." It runs on the ML CST, before lowering, so the
desugared `if` itself never triggers it. The editor offers a quick fix that applies the rewrite.
The 1,040 existing arms are rewritten mechanically by that fix and checked with byte-identical IR.

- [x] `a9f44fc4c` A non-Bool condition reports the condition's line in every flavor (both reported the enclosing
  call's line; shared type-checker bug, [#513](https://github.com/Nimblesite/osprey/issues/513))
- [x] `5be4bdcd0` Default `if` branches take a block expression like a `match` arm, so a branch can hold `let`
  ([#530](https://github.com/Nimblesite/osprey/issues/530)): `if_expression` in
  `tree-sitter-osprey/grammar/expressions.js` takes a bare `expression` today. Fold the `negative`
  helper back into `label` in the Default twin, and keep a declaration-in-branch regression in every
  flavor (Default `if` and ternary, ML, Python, TypeScript, Dart) on one golden
- [x] `df84a8e14` Report a located syntax error at the `match` keyword when ML layout drops `match` arms inside `${…}` instead of a false unlocated "This match has no arms" diagnostic ([#496](https://github.com/Nimblesite/osprey/issues/496)).
- [ ] `bool-match` warning in every flavor that has `if`, with its quick fix
- [ ] Rewrite the corpus's Boolean matches; IR unchanged
- [ ] Phase 2: UCS `is` patterns with `&&` guards, pattern splits (`if x is` + indented
  `pattern => body`) and operator splits (`if score` + indented `>= 2000 => …`), desugared
  linearly with shared failure thunks

## Result payloads and flat `use` binding

`Result<T, E>` carries any error type `E` (`Success { value }` / `Error { message: error }`, [ERR-RESULT], [ERR-PAYLOAD], [ERR-RESULT-FORMAT]) and fallible steps read top to bottom through flat `use` binding ([BLOCK-USE], [BLOCK-USE-RESULT]) or user abort effects (`orFail`, [error-model plan](../safety/error-model.md)). What remains is rewriting the last callback pyramids, making the nesting lint an error, and the whole-repository gate.

Spec homes: [Block Expressions](../../specs/language/0008-BlockExpressions.md), [`Result`](../../specs/language/0004-TypeSystem.md#resultt-e--err-result), [Type System](../../specs/language/0004-TypeSystem.md), [Pattern Matching](../../specs/language/0007-PatternMatching.md), [Testing](../../specs/language/0027-TestingFramework.md), [Built-ins](../../specs/runtime/0012-Built-InFunctions.md) and [ML Flavor Syntax](../../specs/language/0024-MLFlavorSyntax.md). Related contracts: [TYPE-CONSTRAINTS], [PATTERN-NESTED], [TYPE-UNION-POSITIONAL] and [FLAVOR-ML-MATCH].

### Rewrite the remaining pyramids

- [x] Rewrite every remaining callback pyramid with `use`, deepest first, naming inner values where the nesting is data rather than callbacks; remove the lambda type annotations the rewrite makes unnecessary, compare emitted IR before and after each project rewrite, and review each mechanical rewrite by hand. Check: the `closing-run` lint reports nothing under `src/osprey` (`no_shipped_osprey_source_has_a_closing_run` in `osprey-syntax/tests/syntax_suite/closing_runs.rs` pins zero hits across all shipped `.osp`/`.ospml` sources; `daw/test/` moved out in the repo split).

### Nesting lint [LINT-NESTING-LAMBDA]

The static-analysis step of CI phase 1 makes nesting an error with no excluded file; the message points to `use`.

- [ ] Add the lambda-depth and `match`-depth rules (more than 2 deep) beside the closing-run rule in `src/toolchain/crates/osprey-syntax/src/closing_runs.rs` and `src/toolchain/crates/osprey-types/src/source_warnings.rs`, and describe all three in the `[LINT-NESTING-LAMBDA]` section of the Type System spec. The closing-run threshold stays at 8 closers on one line: counting newlines flagged 2865 sites of ordinary layout.
- [ ] Make `closing-run`, lambda depth and `match` depth `deny` by default in `src/toolchain/crates/osprey-types/src/lint_level.rs` (`closing-run` is `warn` today) once the rewrite leaves no site.

### Gate

- [ ] No function in `src/osprey` nests a lambda or a `match` more than 2 deep. Check: the three lint rules are green with no exclusions.
- [ ] `make ci` green with every generic-error, flat-binding and assertion regression; `src/toolchain/crates/run_test_corpus.sh` under GC, ARC and wasm32; the manager packages' E2E suites; `src/osprey/tests/coverage-thresholds.json` not down; deslop `top-offenders` showing no new duplication.

### Design basis

`use x <- f(a, b)` desugars in the parser to `f(a, b, fn(x) => <rest of block>)`, so the checker, inference and codegen see only the ordinary call and lambda ([BLOCK-USE], [LEX-USE-ARROW]). It stays general (while keyword `try` handles only sealed `Arith`, [ARITH-CHECKED]); the bind function is named at the call site because Osprey has no typeclasses or overloading, and multi-step `Result` pipelines can also use a user `control abort -> never` effect with `orFail` ([error-model plan](../safety/error-model.md)). Postfix `?` is rejected because it clashes with `? :` and `?:` ([LEX-RESULT-DEFAULT-TOKEN]).

Sources: [Haskell 2010 Report §3.14](https://www.haskell.org/onlinereport/haskell2010/haskellch3.html), [OCaml binding operators](https://ocaml.org/manual/5.2/bindingops.html), [Jane Street, Let syntax](https://blog.janestreet.com/let-syntax-and-why-you-should-use-it/), [F# computation expressions](https://learn.microsoft.com/en-us/dotnet/fsharp/language-reference/computation-expressions), [Gleam `use` expressions](https://gleam.run/news/v0.25-introducing-use-expressions/), [Gleam, goodbye `try`](https://gleam.run/news/v0.27-hello-panic-goodbye-try/), [Rust `?`](https://doc.rust-lang.org/reference/expressions/operator-expr.html#the-try-propagation-expression), [Elm `Result.andThen`](https://package.elm-lang.org/packages/elm/core/latest/Result#andThen).
