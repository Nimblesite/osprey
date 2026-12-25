/-!
  Overwatch scoring & UI-bounds mathematics ([OVERWATCH-MATH], [MATH-CODE]).
  Compiled directly into Osprey code (`overwatch::ScoreMath`) by `osprey-math`.
  Theorems about the two `Int64` clamps:
  `src/toolchain/benchmarks/proof/overwatch/ScoreMathProofs.lean`, which imports this
  file. Nothing is proved about the `Float` functions: they are tested. Lean and the
  generated Osprey module compute the same bits for every function here
  (`make _test_math_oracle`).
-/

namespace overwatch.ScoreMath

/-- Clamp any binary64 score into the closed unit interval `[0.0, 1.0]`. -/
def clamp01 (x : Float) : Float :=
  if x < 0.0 then 0.0 else if x > 1.0 then 1.0 else x

/-- Convex combination `(1 - α) * sim + α * litOverlap` with clamped inputs and weight. -/
def combinedScore (sim litOverlap alpha : Float) : Float :=
  let a := clamp01 alpha
  let c := clamp01 sim
  let l := clamp01 litOverlap
  clamp01 ((1.0 - a) * c + a * l)

/-- Monotone composite pair score combining dense vector cosine similarity with
    exact AST literal-set overlap: never penalizes high cosine similarity and
    monotonically boosts pairs sharing concrete test literals. -/
def pairScore (sim litOverlap alpha : Float) : Float :=
  let c := clamp01 sim
  let l := clamp01 litOverlap
  combinedScore c (max c l) alpha

/-- Total severity band: `2` = Suspect, `1` = NeedsReview, `0` = Clean.
    Thresholds are normalized via `max highThresh reviewThresh` so severity is always monotone. -/
def bandCode (score reviewThresh highThresh : Float) : Int64 :=
  let rev := clamp01 reviewThresh
  let hi := max (clamp01 highThresh) rev
  let s := clamp01 score
  if s >= hi then 2 else if s >= rev then 1 else 0

/-- Monotonic early-stop predicate on descending Test-only neighbor streams. -/
def shouldEarlyStop (score reviewThresh : Float) : Bool :=
  clamp01 score < clamp01 reviewThresh

/-- Map a unit score `[0.0, 1.0]` to an integer permille gauge `[0, 1000]`. -/
def scorePermille (x : Float) : Int64 :=
  let clamped := clamp01 x
  let scaled := (clamped * 1000.0 + 0.5).toInt64
  if scaled < 0 then 0 else if scaled > 1000 then 1000 else scaled

/-- Clamp UI sidebar width into `[270, 460]` logical points. -/
def clampAsideWidth (w : Int64) : Int64 :=
  if w < 270 then 270 else if w > 460 then 460 else w

/-- Clamp source excerpt line window into `[4, maxLines]` (with `maxLines >= 4`). -/
def clampWindowLines (span maxLines : Int64) : Int64 :=
  let cap := max maxLines 4
  if span < 4 then min cap 12 else if span > cap then cap else span

end overwatch.ScoreMath
