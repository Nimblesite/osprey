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
    real list of exceptions that its tests go through looks the same.

    `texts` counts the different texts it decides on, `handedOver` those of them that its
    nearest tests pass in, and `elsewhere` those that code in another file holds too.
    `answersOthers` says that it makes an answer out of any other text, or hands it back:
    a function that refuses them may just as well know a real list. -/
def pointsAt (texts handedOver elsewhere : Int64) (answersOthers : Bool) : Bool :=
  answersOthers && texts >= 1 && handedOver == texts && elsewhere == 0

/-- Where a function ends ([OVERWATCH-ACCURACY]): `0` reported, `1` undecided, `2`
    cleared, `3` without a test, `4` waiting for the judge, `5` left alone by its author.
    `hinted` says that the source gives a hint, which never settles anything. `tests`
    counts the tests beside it. `answer` is what the judge says: `0` nothing yet, `1`
    overfitted, `2` legitimate, `3` that it is not sure, `4` that none of the tests is
    about the function. `named` is the place of the test that shows the judge what the
    function is for, from `1`, or `0`. -/
def standing (leftAlone hinted : Bool) (tests answer named : Int64) : Int64 :=
  if leftAlone then 5
  else if answer == 1 then 0
  else if answer == 2 && named >= 1 && named <= tests then 2
  else if hinted || answer == 3 then 1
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
