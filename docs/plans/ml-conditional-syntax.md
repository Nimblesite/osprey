# ML-flavor conditional expressions [FLAVOR-ML-IF]

ML-flavor Osprey has no conditional expression, so every branch on a Boolean is a `match` on
`true`/`false`. 137 of the 301 `.ospml` files do this, with 1,040 Boolean arms between them. A nested
Boolean match reads backwards: the `false` case often comes first, and each further test adds an
indent level:

```ml
channelOf (clip, channel) = match clip.clipChannels > channel && channel >= 0
    false => Error(message = IncompatibleLayout(detail = "The output has no such channel."))
    true => match clip.clipChannels == 1
        true => Success(value = clip.clipSamples)
        false => Success(value = interleaved clip channel)
```

## Research

| Source | Form | What Osprey takes from it |
| --- | --- | --- |
| OCaml, SML, F#, Elm, Haskell 2010 | `if c then a else b`, with `else if` chains | One form that every ML-family reader already knows. It is keyword-delimited, so it needs no braces and no parentheses around the condition. |
| GHC `MultiWayIf` (GHC 7.6) | `if \| c1 -> a \| c2 -> b` in its own layout block | A flat multi-way chain. Osprey keeps the layout block and drops the `\|`, because the offside rule already separates the cases. |
| Cheng & Parreaux, *The Ultimate Conditional Syntax*, OOPSLA 2024, Distinguished Paper ([doi:10.1145/3689746](https://doi.org/10.1145/3689746)) | `if` with indented `cond then expr` lines and a final `else`; conditional splits (`if x ==` followed by `0 then …` lines); `is` patterns that flow bindings into the continuation | The multi-way layout form with no `\|`. Splits and `is` are phase 2, because Osprey's `match` already covers literal and constructor dispatch. |
| Harper, "Boolean blindness" (2016), cited by UCS | A branch on a Boolean loses the evidence of why it was true | Boolean branches stay where the test really is Boolean. Matches on constructors stay matches. |

Two candidates were rejected:
- F#'s `elif` adds a keyword where `else if` already reads correctly.
- Default's `cond ? a : b` reads poorly after ML juxtaposition (`f x ? g y : h z`).

## Syntax

```ml
// Two-way.
sign x = if x < 0 then -1 else 1

// Chain: each `else if` starts a line aligned with the `if`.
channelOf (clip, channel) =
    if channel < 0 || channel >= clip.clipChannels then Error(message = noSuchChannel)
    else if clip.clipChannels == 1 then Success(value = clip.clipSamples)
    else Success(value = interleaved clip channel)

// Multi-way: `if` ends its line, and each indented case is `condition then result`.
// The last case is `else result`.
tier score = if
    score >= 2000 then Epic
    score >= 500 then Solid
    else Starter
```

- `else` is mandatory. A conditional is an expression, so each case must yield a value, which keeps
  these chains exhaustive by construction. A missing `else` is a syntax error naming the `if`.
- A branch body may sit on the same line as its `then` or in an indented block on the following
  lines, the same rule a `match` arm body follows.
- The condition must be `bool`. Anything else is the existing Boolean-match type error.

## Semantics: desugaring only

There is no new AST node. The ML parser builds `MlExpr::If`, which lowers through
`desugar::bool_match` exactly as Default's `if` does ([GRAMMAR-IF-ELSE]). The canonical AST, the
inferred types and the LLVM IR of an ML `if` are therefore identical to the Default twin, and
[FLAVOR-IR-EQUIV] proves it. Only the chosen branch is evaluated.

## Keywords

`if`, `then` and `else` become ML keywords. One identifier in the corpus collides with them: a
parameter named `then` in `src/osprey/examples/proof/kernel/src/export.ospml`, which is renamed.

## A Boolean match is a warning

`match c` with exactly the arms `true` and `false` gets the warning `bool-match`: "This match only
tests a Boolean. Write `if … then … else …` instead." The editor offers a quick fix that applies the
rewrite. The 1,040 existing arms are rewritten mechanically by that fix and checked with
byte-identical IR.

## Checklist

- [ ] Lexer: `if`, `then` and `else` keywords; rename the colliding `then` parameter
- [ ] Parser: two-way, `else if` chain and multi-way layout forms; mandatory `else`
- [ ] Lowering through `desugar::bool_match`; ML/Default IR-equivalence twins for every form
- [ ] Regressions in `src/osprey/tests/regressions/` and rejections in `src/osprey/examples/failscompilation/` (missing `else`, non-Bool condition, `then` without a condition)
- [ ] Formatter and tree-sitter highlighting for the new keywords
- [ ] `bool-match` warning in every flavor that has `if`, with its quick fix
- [ ] Rewrite the corpus's Boolean matches; IR unchanged
- [ ] Spec: [ML Flavor Syntax](../specs/language/0024-MLFlavorSyntax.md) and [Pattern Matching](../specs/language/0007-PatternMatching.md#if--else-syntactic-sugar-grammar-if-else)
- [ ] Phase 2: UCS conditional splits and `is` pattern flowing, after review
