import llvm_ops

/-!
[ARITH-CHECKED-MATH] [CORRECT-BY-CONSTRUCTION] [MATH-CODE-LLVM] The checked integer operations every Osprey program runs.

`osprey-codegen`'s build writes LLVM IR from this file: one function for each
definition and width, which answers the number and whether each fault happened.
The compiler puts those functions in the program and calls them for `+`, `-`,
`*`, `/`, `%` and negation. `CheckedMathProofs.lean` is about them, for every pair
of operands at every width.

Division is written with `llvm_ops.lean`, whose operations need a proof that LLVM
defines them for their operands. Take a test away and this file does not compile.
-/

open Llvm

namespace codegen.CheckedMath

/-- `a + b` for signed numbers, and whether the sum is past the type. -/
@[inline] def addSigned (a b : BitVec w) : BitVec w × Bool := (a + b, a.saddOverflow b)

/-- `a - b` for signed numbers, and whether the difference is past the type. -/
@[inline] def subSigned (a b : BitVec w) : BitVec w × Bool := (a - b, a.ssubOverflow b)

/-- `a * b` for signed numbers, and whether the product is past the type. -/
@[inline] def mulSigned (a b : BitVec w) : BitVec w × Bool := (a * b, a.smulOverflow b)

/-- `a + b` for unsigned numbers, and whether the sum is past the type. -/
@[inline] def addUnsigned (a b : BitVec w) : BitVec w × Bool := (a + b, a.uaddOverflow b)

/-- `a - b` for unsigned numbers, and whether the difference is below zero. -/
@[inline] def subUnsigned (a b : BitVec w) : BitVec w × Bool := (a - b, a.usubOverflow b)

/-- `a * b` for unsigned numbers, and whether the product is past the type. -/
@[inline] def mulUnsigned (a b : BitVec w) : BitVec w × Bool := (a * b, a.umulOverflow b)

/-- The quotient of signed numbers rounded toward zero, whether `b` is zero, and whether the quotient is past the type. -/
@[inline] def divSigned (a b : BitVec w) : BitVec w × Bool × Bool :=
  if zero : b = 0 then (0, true, false)
  else if past : a = BitVec.intMin w ∧ b = -1 then (0, false, true)
  else (sdiv a b, false, false)

/-- The quotient of unsigned numbers, and whether `b` is zero. -/
@[inline] def divUnsigned (a b : BitVec w) : BitVec w × Bool :=
  if zero : b = 0 then (0, true) else (udiv a b, false)

/-- The remainder of signed numbers, with the sign of `a`, and whether `b` is zero. Every number divides by `-1` exactly. -/
@[inline] def remSigned (a b : BitVec w) : BitVec w × Bool :=
  if zero : b = 0 then (0, true)
  else if one : b = -1 then (0, false)
  else (srem a b, false)

/-- The remainder of unsigned numbers, and whether `b` is zero. -/
@[inline] def remUnsigned (a b : BitVec w) : BitVec w × Bool :=
  if zero : b = 0 then (0, true) else (urem a b, false)

/-- Whether `a * b` is past `int`, given the wrapped `product`: dividing it by `b` does not give `a` back. -/
@[noinline] def mulSignedWraps (a b product : BitVec 64) : Bool :=
  if zero : b = 0 then false
  else if past : product = BitVec.intMin 64 ∧ b = -1 then true
  else sdiv product b != a

/-- `mulSigned` for wasm32, whose 64-bit overflow intrinsic is a 128-bit multiplication in a library. Factors of 32 bits cannot wrap. -/
@[inline] def mulSignedByParts (a b : BitVec 64) : BitVec 64 × Bool :=
  let product := a * b
  if a + 2147483648 < 4294967296 ∧ b + 2147483648 < 4294967296 then (product, false)
  else (product, mulSignedWraps a b product)

/-- Whether `a * b` is past the unsigned word, given the wrapped `product`. -/
@[noinline] def mulUnsignedWraps (a b product : BitVec 64) : Bool :=
  if zero : b = 0 then false else udiv product b != a

/-- `mulUnsigned` for wasm32. -/
@[inline] def mulUnsignedByParts (a b : BitVec 64) : BitVec 64 × Bool :=
  let product := a * b
  if a < 4294967296 ∧ b < 4294967296 then (product, false)
  else (product, mulUnsignedWraps a b product)

end codegen.CheckedMath
