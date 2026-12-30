/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents who did not write it have signed it
   ([PROOF-GUARD-SIGNED]). A commit on this file names no session, so nobody knows who wrote it. -/
import wide_math

/-!
  The 128-bit multiplication that a WebAssembly program carries is exact ([ARITH-CHECKED-MATH], [CORRECT-BY-CONSTRUCTION],
  [MATH-CODE-LLVM]). `osprey-codegen`'s build writes its IR from `wide_math.lean`. `make _test_wide_math_proofs` checks this
  file on every CI run.

  Stated for every operand.
  Not proved here: that `arithmetic/checked.rs` puts the function behind the name that LLVM calls, `__multi3`, with the lower
  word first.
  Trusted: Lean, and the generator's LLVM target.
-/

namespace codegen.WideMathProofs

open codegen.WideMath

/-- Two halves multiply without wrapping. -/
theorem half_product {x y : Nat} (hx : x < 4294967296) (hy : y < 4294967296) : x * y ≤ 18446744065119617025 :=
  Nat.mul_le_mul (Nat.le_sub_one_of_lt hx) (Nat.le_sub_one_of_lt hy)

/-- The long multiplication of two numbers of two digits, in any base. -/
theorem long_product (base x y u v : Nat) :
    (base * x + y) * (base * u + v) = base * (base * (x * u)) + base * (x * v) + base * (y * u) + y * v := by
  simp only [Nat.add_mul, Nat.mul_add, Nat.mul_assoc, Nat.mul_left_comm x base, Nat.mul_left_comm y base, Nat.add_assoc,
    Nat.add_left_comm (base * (y * u))]

theorem add_nat (a b : BitVec 64) : (a + b).toNat = (a.toNat + b.toNat) % 18446744073709551616 := BitVec.toNat_add a b
theorem mul_nat (a b : BitVec 64) : (a * b).toNat = a.toNat * b.toNat % 18446744073709551616 := BitVec.toNat_mul a b

private theorem joined (high low : BitVec 64) : (high ++ low).toNat = 2 ^ 64 * high.toNat + low.toNat := by
  rw [BitVec.toNat_append, ← Nat.shiftLeft_add_eq_or_of_lt low.isLt, Nat.shiftLeft_eq, Nat.mul_comm]

/-- The two words are the whole product: read as one number of 128 bits, they are what the operands multiply to.

    If this is false: a program on WebAssembly that divides a product back to see whether it fitted gets the wrong answer, and
    goes on with a wrapped number as if it were the product. -/
theorem mulWide_exact (aLow aHigh bLow bHigh : BitVec 64) :
    (mulWide aLow aHigh bLow bHigh).2 ++ (mulWide aLow aHigh bLow bHigh).1 = (aHigh ++ aLow) * (bHigh ++ bLow) := by
  have upper_nat (a : BitVec 64) : (upper a).toNat = a.toNat / 2 ^ 32 := by
    unfold upper
    simp only
    split
    · rename_i zero; exact absurd zero (by decide)
    · show (a.udiv 4294967296).toNat = _
      rw [BitVec.udiv_eq, BitVec.toNat_udiv]; rfl
  let lower (a : BitVec 64) : BitVec 64 := a - upper a * 4294967296
  have lower_nat (a : BitVec 64) : (lower a).toNat = a.toNat % 2 ^ 32 := by
    have ha := a.isLt
    have cut : (upper a * 4294967296).toNat = a.toNat / 2 ^ 32 * 2 ^ 32 := by
      rw [BitVec.toNat_mul, upper_nat]
      show a.toNat / 2 ^ 32 * 4294967296 % 2 ^ 64 = _
      omega
    rw [show lower a = a - upper a * 4294967296 from rfl, BitVec.toNat_sub, cut]; omega
  have mulHigh_nat (a b : BitVec 64) : (mulHigh a b).toNat = a.toNat * b.toNat / 2 ^ 64 := by
    have ha := a.isLt; have hb := b.isLt
    have whole := long_product (2 ^ 32) (a.toNat / 2 ^ 32) (a.toNat % 2 ^ 32) (b.toNat / 2 ^ 32) (b.toNat % 2 ^ 32)
    rw [Nat.div_add_mod, Nat.div_add_mod] at whole
    have aHigh : a.toNat / 2 ^ 32 < 4294967296 := by omega
    have bHigh : b.toNat / 2 ^ 32 < 4294967296 := by omega
    have aLow : a.toNat % 2 ^ 32 < 4294967296 := by omega
    have bLow : b.toNat % 2 ^ 32 < 4294967296 := by omega
    have hh := half_product aHigh bHigh
    have hl := half_product aHigh bLow
    have lh := half_product aLow bHigh
    have ll := half_product aLow bLow
    have steps (middle : BitVec 64) (at_middle : middle = upper a * lower b + upper (lower a * lower b)) :
        mulHigh a b = upper a * upper b + upper middle + upper (lower a * upper b + lower middle) := by rw [at_middle]; rfl
    rw [steps _ rfl]
    simp only [add_nat, mul_nat, upper_nat, lower_nat]
    rw [whole]
    generalize a.toNat / 2 ^ 32 * (b.toNat / 2 ^ 32) = p at *
    generalize a.toNat / 2 ^ 32 * (b.toNat % 2 ^ 32) = q at *
    generalize a.toNat % 2 ^ 32 * (b.toNat / 2 ^ 32) = r at *
    generalize a.toNat % 2 ^ 32 * (b.toNat % 2 ^ 32) = s at *
    omega
  have hal := aLow.isLt; have hbl := bLow.isLt
  apply BitVec.eq_of_toNat_eq
  rw [BitVec.toNat_mul, joined, joined, joined, long_product]
  unfold mulWide
  simp only [add_nat, mul_nat, mulHigh_nat]
  generalize aHigh.toNat * bHigh.toNat = p
  generalize aHigh.toNat * bLow.toNat = q
  generalize aLow.toNat * bHigh.toNat = r
  generalize aLow.toNat * bLow.toNat = s
  omega

/-- The claim above leaves no choice: two words that are put together to the same number are the same two words. -/
private theorem mulWide_exact_only (multiply : BitVec 64 → BitVec 64 → BitVec 64 → BitVec 64 → BitVec 64 × BitVec 64)
    (claim : ∀ aLow aHigh bLow bHigh : BitVec 64,
      (multiply aLow aHigh bLow bHigh).2 ++ (multiply aLow aHigh bLow bHigh).1 = (aHigh ++ aLow) * (bHigh ++ bLow)) :
    multiply = mulWide := by
  funext aLow aHigh bLow bHigh
  have same := (claim aLow aHigh bLow bHigh).trans (mulWide_exact aLow aHigh bLow bHigh).symm
  have number := congrArg BitVec.toNat same
  rw [joined, joined] at number
  have one := (multiply aLow aHigh bLow bHigh).1.isLt; have two := (mulWide aLow aHigh bLow bHigh).1.isLt
  exact Prod.ext (BitVec.eq_of_toNat_eq (by omega)) (BitVec.eq_of_toNat_eq (by omega))

end codegen.WideMathProofs
