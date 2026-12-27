/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import divisor_math
import CheckedMathProofs

/-!
  Where the compiler leaves out the branch to a division fault, that fault cannot happen ([ARITH-CHECKED-MATH],
  [CORRECT-BY-CONSTRUCTION], [MATH-CODE-RUST]). For `x / 8` the compiler asks `mayBeZero` and `mayPass`, which the build of
  `osprey-codegen` writes in Rust from `divisor_math.lean`, and leaves a branch out only where the answer is false.
  `make _test_divisor_math_proofs` checks this file on every CI run.

  Stated, for every width, every dividend and every divisor that a program can write: where the answer is false, the generated
  division reports no such fault.
  Not proved here: that `arithmetic/checked.rs` asks these definitions and hands them the divisor that it prints.
  Trusted: Lean, and the generator's Rust target.
-/

namespace codegen.DivisorMathProofs

open codegen.CheckedMath codegen.CheckedMathProofs

/-- The compiler prints a divisor of `w` bits as a number between the least signed and the largest unsigned one. -/
def Printed (w : Nat) (n : Int) : Prop := -2 ^ (w - 1) ≤ n ∧ n < 2 ^ w

theorem printed_zero {n : Int} (printed : Printed w n) (hw : 0 < w) (zero : BitVec.ofInt w n = 0) : n = 0 := by
  have same : (BitVec.ofInt w n).toNat = 0 := by rw [zero]; simp
  obtain ⟨m, rfl⟩ : ∃ m, w = m + 1 := ⟨w - 1, by omega⟩
  rw [BitVec.toNat_ofInt] at same
  unfold Printed at printed
  simp only [Nat.add_sub_cancel] at printed
  have double : (2 : Int) ^ (m + 1) = 2 * 2 ^ m := by rw [Int.pow_succ]; omega
  have positive : (0 : Int) < 2 ^ m := Int.pow_pos (by decide)
  have cast : ((2 ^ (m + 1) : Nat) : Int) = 2 * 2 ^ m := by push_cast; exact double
  rw [cast] at same
  have := Int.emod_nonneg n (b := 2 * 2 ^ m) (by omega)
  have divides : n % (2 * 2 ^ m) = 0 := by omega
  obtain ⟨k, hk⟩ := Int.dvd_of_emod_eq_zero divides
  have low : -1 < k := by
    refine Decidable.byContradiction fun h => ?_
    have := Int.mul_le_mul_of_nonneg_left (show k ≤ -1 by omega) (show 0 ≤ 2 * (2 : Int) ^ m by omega)
    omega
  have high : k < 1 := by
    refine Decidable.byContradiction fun h => ?_
    have := Int.mul_le_mul_of_nonneg_left (show 1 ≤ k by omega) (show 0 ≤ 2 * (2 : Int) ^ m by omega)
    omega
  rw [hk, show k = 0 by omega, Int.mul_zero]

/-- If this is false, the compiler leaves out the check of a divisor that is zero, and the division stops the program or answers nonsense. -/
theorem settled_zero (a : BitVec w) (divisor : Int64) (hw : 0 < w) (printed : Printed w divisor.toInt)
    (never : DivisorMath.mayBeZero divisor = false) :
    (divSigned a (BitVec.ofInt w divisor.toInt)).2.1 = false ∧ (divUnsigned a (BitVec.ofInt w divisor.toInt)).2 = false ∧
    (remSigned a (BitVec.ofInt w divisor.toInt)).2 = false ∧ (remUnsigned a (BitVec.ofInt w divisor.toInt)).2 = false := by
  have other : BitVec.ofInt w divisor.toInt ≠ 0 := fun zero => by
    have none := printed_zero printed hw zero
    have : divisor = 0 := Int64.toInt_inj.mp (by simpa using none)
    simp [DivisorMath.mayBeZero, this] at never
  have signed := mt (zero_iff _).mpr other
  have unsigned : (BitVec.ofInt w divisor.toInt).toNat ≠ 0 := fun h => other (BitVec.eq_of_toNat_eq (by simpa using h))
  simp only [← Bool.not_eq_true, divSigned_by_zero, divUnsigned_by_zero, remSigned_by_zero, remUnsigned_by_zero]
  exact ⟨signed, unsigned, signed, unsigned⟩

/-- If this is false, the compiler leaves out the overflow check of a division that can overflow, and the lowest number divided by -1 stops the program. -/
theorem settled_past (a : BitVec w) (divisor : Int64) (signed : Signed w divisor.toInt)
    (never : DivisorMath.mayPass divisor = false) : (divSigned a (BitVec.ofInt w divisor.toInt)).2.2 = false := by
  rw [← Bool.not_eq_true, divSigned_fault]
  rintro ⟨nonzero, past⟩
  have nonzero' := mt (zero_iff _).mp nonzero
  have hw := some_bits nonzero'
  have one := ((quotient_past nonzero').mp past).2
  have same := congrArg BitVec.toInt one
  rw [minus_one hw, BitVec.toInt_ofInt_eq_self hw signed.1 signed.2] at same
  have : divisor = -1 := Int64.toInt_inj.mp (by rw [same]; decide)
  simp [DivisorMath.mayPass, this] at never

end codegen.DivisorMathProofs
