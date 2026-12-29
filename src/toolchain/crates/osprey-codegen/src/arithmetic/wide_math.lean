import llvm_ops

/-!
[ARITH-CHECKED-MATH] [CORRECT-BY-CONSTRUCTION] [MATH-CODE-LLVM] The 128-bit multiplication of a WebAssembly program.

WebAssembly multiplies 64 bits. LLVM still multiplies 128 where a program divides a product back to test it, and calls
`__multi3` for that. `osprey-codegen`'s build writes the function's IR from this file. `WideMathProofs.lean` is about it, for
every pair of operands.
-/

open Llvm

namespace codegen.WideMath

/-- The upper 32 bits of `a`. -/
@[inline] def upper (a : BitVec 64) : BitVec 64 :=
  let size := 4294967296
  if zero : size = 0 then 0 else udiv a size

/-- The upper 64 bits of the product of two unsigned words. -/
@[inline] def mulHigh (a b : BitVec 64) : BitVec 64 :=
  let aHigh := upper a
  let aLow := a - aHigh * 4294967296
  let bHigh := upper b
  let bLow := b - bHigh * 4294967296
  let middle := aHigh * bLow + upper (aLow * bLow)
  let carried := upper middle
  aHigh * bHigh + carried + upper (aLow * bHigh + (middle - carried * 4294967296))

/-- The lower and the upper word of the product of two numbers of 128 bits, each given as its lower and its upper word. -/
@[inline] def mulWide (aLow aHigh bLow bHigh : BitVec 64) : BitVec 64 × BitVec 64 :=
  (aLow * bLow, mulHigh aLow bLow + aHigh * bLow + aLow * bHigh)

end codegen.WideMath
