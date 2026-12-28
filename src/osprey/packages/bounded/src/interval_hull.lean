/-!
  The rules of `@osprey/bounded` for the numbers two intervals hold together, and for
  `min`, `max` and `shiftRight` ([CORRECT-BY-CONSTRUCTION], [MATH-CODE]). `osprey math`
  compiles this file into `bounded::IntervalHull`; the checker runs no other copy.
  `src/toolchain/benchmarks/proof/tools/IntervalHullProofs.lean` proves what each rule
  answers, for every `int`. An interval is its two ends, both included.
-/

namespace bounded.IntervalHull

/-- The least number of either interval. -/
def hullLow (aLo bLo : Int64) : Int64 := min aLo bLo

/-- The greatest number of either interval. -/
def hullHigh (aHi bHi : Int64) : Int64 := max aHi bHi

/-- Whether some number is in both intervals. -/
def overlaps (aLo aHi bLo bHi : Int64) : Bool := max aLo bLo <= min aHi bHi

/-- The least number in both intervals, and the least `max` of two numbers from them. -/
def upperLow (aLo bLo : Int64) : Int64 := max aLo bLo

/-- The greatest number in both intervals, and the greatest `min` of two numbers from them. -/
def lowerHigh (aHi bHi : Int64) : Int64 := min aHi bHi

/-- Whether every count shifts by itself: there is one, none is negative and none is a whole word or more. -/
def countKnown (cLo cHi : Int64) : Bool := cLo >= 0 && cLo <= cHi && cHi <= 63

/-- The least `shiftRight` of a number from `aLo` on by a count of the interval. Shifting
    moves a number toward `0`, or toward `-1` when it is negative. -/
def shiftedLow (aLo cLo cHi : Int64) : Int64 :=
  if countKnown cLo cHi then
    if aLo < 0 then aLo >>> cLo else aLo >>> cHi
  else min aLo 0

/-- The greatest `shiftRight` of a number up to `aHi` by a count of the interval. -/
def shiftedHigh (aHi cLo cHi : Int64) : Int64 :=
  if countKnown cLo cHi then
    if aHi < 0 then aHi >>> cHi else aHi >>> cLo
  else max aHi (-1)

end bounded.IntervalHull
