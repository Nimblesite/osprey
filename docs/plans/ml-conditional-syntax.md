# ML-flavor conditional expressions [FLAVOR-ML-IF]

ML-flavor Osprey has no conditional expression, so every branch on a Boolean is a `match` on
`true`/`false`. 137 of the 301 `.ospml` files do this, with 1,040 Boolean arms between them. A nested
Boolean match reads backwards: the `false` case often comes first, and each further test adds an
indent level:

```ml
channelOf (clip, channel) = match clip.clipChannels > channel && channel >= 0
    false => Failure(error = IncompatibleLayout(detail = "The output has no such channel."))
    true => match clip.clipChannels == 1
        true => Success(value = clip.clipSamples)
        false => Success(value = interleaved clip channel)
```

## Research

| Source | Form | What Osprey takes from it |
| --- | --- | --- |
| OCaml, SML, F#, Elm, Haskell 2010 | `if c then a else b`, with `else if` chains | The two-way form with `else if` chains, keyword-delimited, so it needs no braces and no parentheses around the condition. The `then` is replaced by ML-Osprey's branch arrow `=>`. |
| GHC `MultiWayIf` (GHC 7.6) | `if \| c1 -> a \| c2 -> b` in its own layout block | A flat multi-way chain. Osprey keeps the layout block and drops the `\|`, because the offside rule already separates the cases. |
| Cheng & Parreaux, *The Ultimate Conditional Syntax*, OOPSLA 2024, Distinguished Paper ([doi:10.1145/3689746](https://doi.org/10.1145/3689746)) | `if` with indented `cond then expr` lines and a final `else`; conditional splits (`if x ==` followed by `0 then …` lines); `is` patterns that flow bindings into the continuation | The multi-way layout form with no `\|`, with `=>` for `then`. Splits and `is` are phase 2, because Osprey's `match` already covers literal and constructor dispatch. |
| Harper, "Boolean blindness" (2016), cited by UCS | A branch on a Boolean loses the evidence of why it was true | Boolean branches stay where the test really is Boolean. Matches on constructors stay matches. |

Three candidates were rejected:
- `then` (OCaml/F#): ML-flavor Osprey already spells every branch `=>` (`match`, `handle`, lambdas,
  `finally`), and published packages name functions and parameters `then`, so a `then` keyword
  breaks them while a contextual one is ambiguous (`if satSub now then > 0 then …`). The first
  build shipped it; the adversarial review ([target/ml-if-review.md], OspreyAntigravity1) shredded
  it and it was replaced the same day.
- F#'s `elif` adds a keyword where `else if` already reads correctly.
- Default's `cond ? a : b` reads poorly after ML juxtaposition (`f x ? g y : h z`).

## Syntax

```ml
// Two-way: the condition ends at `=>`, as every ML branch does.
sign x = if x < 0 => -1 else 1

// Chain: each `else if` starts a line aligned with the `if`, or indented under it.
channelOf (clip, channel) =
    if channel < 0 || channel >= clip.clipChannels => Failure(error = noSuchChannel)
    else if clip.clipChannels == 1 => Success(value = clip.clipSamples)
    else Success(value = interleaved clip channel)

// Multi-way: `if` ends its line, and each indented case is `condition => result`.
// The last case is `else => result`.
tier score = if
    score >= 2000 => Epic
    score >= 500 => Solid
    else => Starter
```

- `else` is mandatory. A conditional is an expression, so each case must yield a value, which keeps
  these chains exhaustive by construction. A missing `else` is a syntax error naming the `if`.
- A multi-way `if` needs at least one condition before its `else`, and nothing may follow the `else`.
- A branch body may sit on the same line as its `=>` or in an indented block on the following
  lines, the same rule a `match` arm body follows.
- `if` that ends its line opens a layout region even inside brackets, as a `=>` does, so a
  multi-way `if` works inside `( … )`, `[ … ]` and `{ … }`.
- `if` is a prefix expression whose last branch extends as far right as it can: `1 + if a => 2
  else 3 + 4` adds `3 + 4` in the `else` branch.
- The condition must be `bool`. Anything else is the existing Boolean-match type error.

## Semantics: desugaring only

There is no new AST node. The ML parser builds `MlExpr::If`, which lowers through
`desugar::bool_match` exactly as Default's `if` does ([GRAMMAR-IF-ELSE]). The canonical AST, the
inferred types and the LLVM IR of an ML `if` are therefore identical to the Default twin, and
[FLAVOR-IR-EQUIV] proves it. Only the chosen branch is evaluated.

## Keywords

`if` and `else` become ML keywords. No published package names either, so nothing collides;
`then` stays an ordinary name.

## A Boolean match is a warning

`match c` with exactly the arms `true` and `false` gets the warning `bool-match`: "This match only
tests a Boolean. Write `if … => … else …` instead." It runs on the ML CST, before lowering, so the
desugared `if` itself never triggers it. The editor offers a quick fix that applies the rewrite.
The 1,040 existing arms are rewritten mechanically by that fix and checked with byte-identical IR.

## Checklist

- [x] Lexer: `if` and `else` keywords; `if` at the end of a line opens a layout region
- [x] Parser: two-way, `else if` chain and multi-way layout forms; mandatory `else`; one error per
  broken `if`, with recovery that never crosses its enclosing bracket
- [x] Lowering through `desugar::bool_match`, the condition keeping its source position
- [x] Regression twins (`basics/pattern_matching/conditional_expressions.test.{ospml,osp}`): every
  form, nesting, inside brackets and lists, block-bodied cases, precedence, laziness
- [x] Rejections in `src/osprey/examples/failscompilation/ml_if_*`: missing `else` (both forms),
  missing `=>` (also inside a list), case after `else`, `else` alone, `else` without `=>`, non-Bool
  condition
- [ ] A non-Bool condition reports the condition's line (today both flavors report the enclosing
  call's line; shared type-checker bug, [#513](https://github.com/Nimblesite/osprey/issues/513))
- [x] tree-sitter-osprey-ml for every form (`if` is an external token that re-opens layout like
  `=>`), corpus test `test/corpus/conditionals.txt`, and `if`/`else` in the TextMate grammar
- [x] Formatter round-trip for every form (`osprey fmt --check` leaves the regression twin unchanged)
- [ ] Default `if` branches take a block expression like a `match` arm, so a branch can hold `let`
  ([#530](https://github.com/Nimblesite/osprey/issues/530)): `if_expression` in
  `tree-sitter-osprey/grammar/expressions.js` takes a bare `expression` today. Fold the `negative`
  helper back into `label` in the Default twin, and keep a declaration-in-branch regression in every
  flavor (Default `if` and ternary, ML, Python, TypeScript, Dart) on one golden
- [ ] `bool-match` warning in every flavor that has `if`, with its quick fix
- [ ] Rewrite the corpus's Boolean matches; IR unchanged
- [x] Spec: [ML Flavor Syntax](../specs/language/0024-MLFlavorSyntax.md#conditionals-flavor-ml-if)
- [ ] Phase 2: UCS `is` patterns with `&&` guards, pattern splits (`if x is` + indented
  `pattern => body`) and operator splits (`if score` + indented `>= 2000 => …`), desugared
  linearly with shared failure thunks
