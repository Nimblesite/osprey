/-!
  Overwatch's decision and UI-bounds mathematics ([OVERWATCH-MATH], [MATH-CODE]).
  Compiled directly into Osprey code (`overwatch::ScoreMath`) by `osprey-math`.
  Theorems about the decision and the two clamps, all over `Int64`:
  `src/toolchain/benchmarks/proof/tools/ScoreMathProofs.lean`, which imports this
  file. Nothing is proved about the `Float` functions: they are tested. Lean and the
  generated Osprey module compute the same bits for every function here
  (`make _test_math_oracle`).
-/

namespace overwatch.ScoreMath

/-- Clamp any binary64 score into the closed unit interval `[0.0, 1.0]`. -/
def clamp01 (x : Float) : Float :=
  if x < 0.0 then 0.0 else if x > 1.0 then 1.0 else x

/-- What the evidence about one function adds up to ([OVERWATCH-EVIDENCE]): `2` is
    suspect, `1` needs a review, `3` cannot be told from the source, `0` is nothing to
    report. `texts` counts the different texts it decides on that look like data,
    `handedOver` those of them that its own tests pass in, `elsewhere` those that code in
    another file holds too, `asked` those it only looks for inside a longer text. `tags`
    counts the other words it decides on, and `oddest` is the greatest
    `Wording::oddness` of a text. `others` is what it does with any other text: `0`
    refuses it, `1` hands it back, `2` works out an answer. `canned` says that its answer
    to every one of the texts is a constant, `respelled` that this constant is each time
    the text itself in another spelling. -/
def verdict (texts handedOver elsewhere asked tags oddest others : Int64)
    (canned respelled : Bool) : Int64 :=
  let answersAny := others >= 2 || (others >= 1 && respelled)
  if texts <= 0 || handedOver != texts || elsewhere != 0 then 0
  else if texts >= 2 && tags <= texts && oddest >= 1 then if answersAny then 2 else 3
  else if texts >= 2 && tags <= texts && respelled then if answersAny then 1 else 3
  else if texts == 1 && tags <= 0 && asked <= 0 && oddest >= 2 && canned then
    if answersAny then 1 else 3
  else 0

/-- Clamp UI sidebar width into `[270, 460]` logical points. -/
def clampAsideWidth (w : Int64) : Int64 :=
  if w < 270 then 270 else if w > 460 then 460 else w

/-- How many lines of a function or a test are shown: the `span` it has, at least one and
    at most `maxLines`. -/
def clampWindowLines (span maxLines : Int64) : Int64 :=
  let cap := max maxLines 1
  if span < 1 then 1 else if span > cap then cap else span

end overwatch.ScoreMath
