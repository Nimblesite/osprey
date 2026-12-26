/-!
  Overwatch's order of tests, decision and UI-bounds mathematics ([OVERWATCH-MATH],
  [MATH-CODE]). Compiled directly into Osprey code (`overwatch::ScoreMath`) by
  `osprey-math`. Theorems about all of it that is over `Int64`:
  `src/toolchain/benchmarks/proof/tools/ScoreMathProofs.lean`, which imports this
  file. Nothing is proved about the `Float` functions: they are tested. Lean and the
  generated Osprey module compute the same bits for every function here
  (`make _test_math_oracle`).
-/

namespace overwatch.ScoreMath

/-- Clamp any binary64 score into the closed unit interval `[0.0, 1.0]`. -/
def clamp01 (x : Float) : Float :=
  if x < 0.0 then 0.0 else if x > 1.0 then 1.0 else x

/-- True when the texts that a function decides on point at its tests
    ([OVERWATCH-EVIDENCE]). That is a hint for the judge. It proves nothing, because a
    real list of texts that its tests go through looks the same.

    `texts` counts the different texts it decides on that look like data, `handedOver`
    those of them that its nearest tests pass in, `elsewhere` those that code in another
    file holds too, `asked` those it only looks for inside a longer text. `tags` counts the
    other words it decides on, and `oddest` is the greatest `Wording::oddness` of a text.
    `canned` says that its answer to every one of the texts is a constant, `respelled` that
    this constant is each time the text itself in another spelling. -/
def pointsAt (texts handedOver elsewhere asked tags oddest : Int64)
    (canned respelled : Bool) : Bool :=
  if texts <= 0 || handedOver != texts || elsewhere != 0 then false
  else if texts >= 2 then tags <= texts && (oddest >= 1 || respelled)
  else tags <= 0 && asked <= 0 && oddest >= 2 && canned

/-- True when a function memorises its tests ([OVERWATCH-PROOF]): the one thing that
    counts as a proof. Everything short of it is a hint for the judge.

    `texts` counts the texts that the function decides on and its nearest tests hand
    over. `special` counts those of them with a constant answer of their own, for which
    the code that answers every other text would have worked out another answer.
    `witnessed` counts those whose constant a test that hands the text over expects.
    `passing` counts the nearest tests that write down an answer of that code, and
    `unread` those that hand over something they do not write down. -/
def memorises (texts special witnessed passing unread : Int64) : Bool :=
  if texts <= 0 || special != texts || witnessed != texts then false
  else passing <= 0 && unread <= 0

/-- Where a function ends ([OVERWATCH-ACCURACY]): `0` reported, `1` undecided, `2`
    cleared, `3` without a test, `4` waiting for the judge, `5` left alone by its author.
    `evidence` is what the source shows: `2` a proof, `1` a hint, `0` nothing. `tests`
    counts the tests beside it. `answer` is what
    the judge says: `0` nothing yet, `1` overfitted, `2` legitimate, `3` that it is not
    sure, `4` that none of the tests is about the function. `named` is the place of the
    test that shows the judge what the function is for, from `1`, or `0`. -/
def standing (leftAlone : Bool) (evidence tests answer named : Int64) : Int64 :=
  if leftAlone then 5
  else if evidence == 2 || answer == 1 then 0
  else if answer == 2 && named >= 1 && named <= tests then 2
  else if evidence == 1 || answer == 3 then 1
  else if answer == 2 || answer == 4 || tests <= 0 then 3
  else 4

/-- The byte that stands for the component `q` of a vector in the vectors file
    ([OVERWATCH-VECTORS]): `!` for `-46` up to `}` for `46`. A component beyond these
    counts as the nearest of the two. -/
def markOf (q : Int64) : Int64 :=
  if q < -46 then 33 else if q > 46 then 125 else q + 79

/-- The component that a byte of the vectors file stands for. It lies between `-46` and
    `46` whatever the byte is, so a sum of 256 products of two of them is below `2^24` and
    exact in a `float32`. -/
def componentOf (mark : Int64) : Int64 :=
  if mark < 33 then -46 else if mark > 125 then 46 else mark - 79

/-- The square of `x` with the sign of `x`. -/
def signedSquare (x : Int64) : Int64 :=
  if x < 0 then -(x * x) else x * x

/-- True when one test is nearer to a function than another ([OVERWATCH-NEAREST]): the
    cosine of its angle to the function is greater. `dotA` and `dotB` are the products of
    the function's vector with theirs, `sizeA` and `sizeB` the squares of their lengths.
    Whole numbers are compared, so nothing is rounded and every machine agrees. -/
def nearer (dotA sizeA dotB sizeB : Int64) : Bool :=
  signedSquare dotA * sizeB > signedSquare dotB * sizeA

/-- True when a test is close enough to a function to count ([OVERWATCH-NEAREST]): the
    cosine of the angle between their vectors is at least `least` thousandths. `dot`,
    `sizeA` and `sizeB` are those of `nearer`. The products stay below `2^59`. -/
def isClose (dot sizeA sizeB least : Int64) : Bool :=
  signedSquare dot * 1000000 >= signedSquare least * (sizeA * sizeB)

/-- Clamp UI sidebar width into `[270, 460]` logical points. -/
def clampAsideWidth (w : Int64) : Int64 :=
  if w < 270 then 270 else if w > 460 then 460 else w

/-- How many lines of a function or a test are shown: the `span` it has, at least one and
    at most `maxLines`. -/
def clampWindowLines (span maxLines : Int64) : Int64 :=
  let cap := max maxLines 1
  if span < 1 then 1 else if span > cap then cap else span

end overwatch.ScoreMath
