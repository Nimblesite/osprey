/-!
[MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] [ARITH-EFFECT-CONST] Constant arithmetic on `int`.

`osprey-types`'s build writes its Rust from this file, so the type checker folds
`1 + 2` with these definitions and no hand-written copy. `FoldMathProofs.lean`
proves them for every pair of `int`s: a folded answer is the exact one, and an
answer that is not an `int` is never folded.
-/

namespace types.FoldMath

/-- Whether `a + b` is an `int`. -/
def sumFits (a b : Int64) : Bool :=
  if b < 0 then a >= -9223372036854775808 - b else a <= 9223372036854775807 - b

/-- `a + b`; meaningful when `sumFits`. -/
def sum (a b : Int64) : Int64 := a + b

/-- Whether `a - b` is an `int`. -/
def differenceFits (a b : Int64) : Bool :=
  if b < 0 then a <= 9223372036854775807 + b else a >= -9223372036854775808 + b

/-- `a - b`; meaningful when `differenceFits`. -/
def difference (a b : Int64) : Int64 := a - b

/-- Whether `a * b` is an `int`: dividing the wrapped product gives `b` back. -/
def productFits (a b : Int64) : Bool :=
  if a == 0 then true
  else if a == -1 then b != -9223372036854775808
  else a * b / a == b

/-- `a * b`; meaningful when `productFits`. -/
def product (a b : Int64) : Int64 := a * b

/-- Whether `-a` is an `int`: every `int` but the least. -/
def negationFits (a : Int64) : Bool := a != -9223372036854775808

/-- `-a`; meaningful when `negationFits`. -/
def negation (a : Int64) : Int64 := 0 - a

/-- The remainder of `a` by `b`, with the sign of `a`; meaningful when `b` is not `0`. -/
def remainder (a b : Int64) : Int64 :=
  if b == -1 then 0 else a - a / b * b

end types.FoldMath
