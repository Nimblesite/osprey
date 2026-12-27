/-!
  The interval rules of `@osprey/bounded` ([CORRECT-BY-CONSTRUCTION], [MATH-CODE]). The
  checker runs no other copy of them: `osprey math` compiles this file into
  `bounded::IntervalMath`, and `src/toolchain/benchmarks/proof/tools/IntervalMathProofs.lean`
  imports this same file and proves what each rule answers, for every `int`.

  An interval is its two ends, both included. A rule about two intervals takes
  `aLo aHi bLo bHi`. `…Known` says whether the rule can give a range at all; where it is
  false, `…Low` and `…High` mean nothing. `-9223372036854775808` and `9223372036854775807`
  are the least and the greatest `int`; a generated module cannot hold the first as a constant.
-/

namespace bounded.IntervalMath

/-- Whether `a + b` is an `int`. -/
def sumFits (a b : Int64) : Bool :=
  if b < 0 then a >= -9223372036854775808 - b else a <= 9223372036854775807 - b

/-- Whether `a - b` is an `int`. -/
def differenceFits (a b : Int64) : Bool :=
  if b < 0 then a <= 9223372036854775807 + b else a >= -9223372036854775808 + b

/-- Whether `a * b` is an `int`: dividing the wrapped product gives `b` back. -/
def productFits (a b : Int64) : Bool :=
  if a == 0 then true
  else if a == -1 then b != -9223372036854775808
  else a * b / a == b

/-- `a + b`, held at the end of `int` that it passes. -/
def cappedSum (a b : Int64) : Int64 :=
  if sumFits a b then a + b else if b < 0 then -9223372036854775808 else 9223372036854775807

/-- `a - b`, held at the end of `int` that it passes. -/
def cappedDifference (a b : Int64) : Int64 :=
  if differenceFits a b then a - b else if b < 0 then 9223372036854775807 else -9223372036854775808

/-- `a * b`, held at the end of `int` that it passes. -/
def cappedProduct (a b : Int64) : Int64 :=
  if productFits a b then a * b else if (a < 0) == (b < 0) then 9223372036854775807 else -9223372036854775808

/-- The least of four numbers. -/
def least (a b c d : Int64) : Int64 := min (min a b) (min c d)

/-- The greatest of four numbers. -/
def greatest (a b c d : Int64) : Int64 := max (max a b) (max c d)

/-- Whether the second interval lies inside the first. -/
def covers (aLo aHi bLo bHi : Int64) : Bool := bLo >= aLo && bHi <= aHi

/-- Whether no sum of the two intervals overflows. -/
def sumKnown (aLo aHi bLo bHi : Int64) : Bool := sumFits aLo bLo && sumFits aHi bHi

/-- Whether no difference of the two intervals overflows. -/
def differenceKnown (aLo aHi bLo bHi : Int64) : Bool :=
  differenceFits aLo bHi && differenceFits aHi bLo

/-- Whether no product of the two intervals overflows. -/
def productKnown (aLo aHi bLo bHi : Int64) : Bool :=
  productFits aLo bLo && productFits aLo bHi && productFits aHi bLo && productFits aHi bHi

/-- The least product of the two intervals, held at the ends of `int`. -/
def productLow (aLo aHi bLo bHi : Int64) : Int64 :=
  least (cappedProduct aLo bLo) (cappedProduct aLo bHi) (cappedProduct aHi bLo) (cappedProduct aHi bHi)

/-- The greatest product of the two intervals, held at the ends of `int`. -/
def productHigh (aLo aHi bLo bHi : Int64) : Int64 :=
  greatest (cappedProduct aLo bLo) (cappedProduct aLo bHi) (cappedProduct aHi bLo) (cappedProduct aHi bHi)

/-- Whether `intDiv` has a range: every divisor is at least one. -/
def quotientKnown (bLo bHi : Int64) : Bool := bLo >= 1 && bLo <= bHi

/-- The least quotient, for divisors of at least one. -/
def quotientLow (aLo bLo bHi : Int64) : Int64 := min (aLo / bLo) (aLo / bHi)

/-- The greatest quotient, for divisors of at least one. -/
def quotientHigh (aHi bLo bHi : Int64) : Int64 := max (aHi / bLo) (aHi / bHi)

/-- Whether `%` has a range that starts at zero. -/
def remainderKnown (aLo bLo bHi : Int64) : Bool := aLo >= 0 && bLo >= 1 && bHi >= 1

/-- What no remainder is above. -/
def remainderHigh (aHi bHi : Int64) : Int64 := min aHi (bHi - 1)

/-- Whether `bitAnd` has a range that starts at zero: one side is never negative. -/
def maskKnown (aLo bLo : Int64) : Bool := aLo >= 0 || bLo >= 0

/-- What no `bitAnd` is above. -/
def maskHigh (aLo aHi bLo bHi : Int64) : Int64 :=
  if aLo >= 0 && bLo >= 0 then min aHi bHi else if aLo >= 0 then aHi else bHi

/-- The comparison that holds exactly when `relation` does not. The comparisons are `0` for
    `<`, `1` for `<=`, `2` for `>`, `3` for `>=`, `4` for `==` and `5` for `!=`. -/
def negated (relation : Int64) : Int64 :=
  if relation == 0 then 3
  else if relation == 1 then 2
  else if relation == 2 then 1
  else if relation == 3 then 0
  else if relation == 4 then 5
  else 4

/-- The comparison that says the same with its two sides swapped. -/
def flipped (relation : Int64) : Int64 :=
  if relation == 0 then 2
  else if relation == 1 then 3
  else if relation == 2 then 0
  else if relation == 3 then 1
  else relation

/-- The least number of the first interval that can stand in `relation` to one of the second. -/
def narrowedLow (relation aLo aHi bLo bHi : Int64) : Int64 :=
  if relation == 2 then
    if bLo < 9223372036854775807 then max aLo (bLo + 1) else aLo
  else if relation == 3 || relation == 4 then max aLo bLo
  else if relation == 5 && bLo == bHi && bLo == aLo && aLo < aHi then aLo + 1
  else aLo

/-- The greatest number of the first interval that can stand in `relation` to one of the second. -/
def narrowedHigh (relation aLo aHi bLo bHi : Int64) : Int64 :=
  if relation == 0 then
    if bHi > -9223372036854775808 then min aHi (bHi - 1) else aHi
  else if relation == 1 || relation == 4 then min aHi bHi
  else if relation == 5 && bLo == bHi && bHi == aHi && aLo < aHi then aHi - 1
  else aHi

end bounded.IntervalMath
