/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import divisor_math
import CheckedMathProofs

/-!
  Where the compiler leaves out the branch to a division fault, that fault cannot happen, and where it can happen the branch
  stays ([ARITH-CHECKED-MATH], [CORRECT-BY-CONSTRUCTION], [MATH-CODE-RUST]). For `x / 8` the compiler asks `mayBeZero` and
  `mayPass`, which the build of `osprey-codegen` writes in Rust from `divisor_math.lean`, and leaves a branch out only where the
  answer is false. `make _test_divisor_math_proofs` checks this file on every CI run.

  Stated for every dividend and every divisor of 64 bits. The compiler asks for no other width: `settled` in
  `arithmetic/checked.rs` keeps every branch of a narrower division.
  Not proved here: that `arithmetic/checked.rs` asks these definitions and hands them the divisor that it prints.
  Trusted: Lean, and the generator's Rust target.
-/

namespace codegen.DivisorMathProofs

open codegen.DivisorMath codegen.CheckedMath codegen.CheckedMathProofs

theorem zero_word (d : Int64) : d.toBitVec.toInt = 0 ↔ d = 0 := by
  rw [← Int64.toInt_inj]; rfl

theorem zero_word_unsigned (d : Int64) : d.toBitVec.toNat = 0 ↔ d = 0 := by
  rw [← zero_word, ← zero_iff, ← BitVec.toNat_inj]; rfl

/-- The compiler leaves the check for zero out exactly for the divisors by which the four divisions are exact with no check:
    the dividend is the quotient times the divisor plus the remainder, and the remainder is smaller than the divisor and has the
    sign of the dividend. The one quotient that is past 64 bits is reported by the other check. And where the compiler keeps the
    check, all four report the divisor.

    If this is false: the compiler leaves out the check of a divisor that is zero, and the program goes on with an answer that
    is not there, or it guards against an error that cannot happen. -/
theorem zero_check_exact (a : BitVec 64) (d : Int64) :
    (mayBeZero d = false ↔
      a.toNat = (divUnsigned a d.toBitVec).1.toNat * d.toBitVec.toNat + (remUnsigned a d.toBitVec).1.toNat ∧
        (remUnsigned a d.toBitVec).1.toNat < d.toBitVec.toNat) ∧
    (mayBeZero d = false ↔
      ((divSigned a d.toBitVec).2.2 = true ∨
        a.toInt = (divSigned a d.toBitVec).1.toInt * d.toInt + (remSigned a d.toBitVec).1.toInt) ∧
      (remSigned a d.toBitVec).1.toInt.natAbs < d.toInt.natAbs ∧ 0 ≤ (remSigned a d.toBitVec).1.toInt * a.toInt) ∧
    (mayBeZero d = true ↔ (divUnsigned a d.toBitVec).2 = true ∧ (remUnsigned a d.toBitVec).2 = true ∧
      (divSigned a d.toBitVec).2.1 = true ∧ (remSigned a d.toBitVec).2 = true) := by
  have asked : mayBeZero d = true ↔ d.toInt = 0 := by rw [show d.toInt = 0 ↔ d = 0 from zero_word d]; simp [mayBeZero]
  have left : mayBeZero d = false ↔ d.toInt ≠ 0 := by rw [ne_eq, ← asked, Bool.not_eq_true]
  have plain : d.toBitVec.toNat = 0 ↔ d.toInt = 0 := (zero_word_unsigned d).trans (zero_word d).symm
  refine ⟨?_, ?_, ?_⟩
  · rw [left]
    constructor
    · intro nonzero
      have some : d.toBitVec.toNat ≠ 0 := mt plain.mp nonzero
      rw [divUnsigned_exact a _ (by rw [← Bool.not_eq_true, divUnsigned_by_zero]; exact some),
        remUnsigned_exact a _ (by rw [← Bool.not_eq_true, remUnsigned_by_zero]; exact some)]
      have := Nat.div_add_mod a.toNat d.toBitVec.toNat
      rw [Nat.mul_comm] at this
      exact ⟨this.symm, Nat.mod_lt _ (by omega)⟩
    · rintro ⟨_, below⟩ zero
      have := plain.mpr zero
      omega
  · rw [left]
    constructor
    · intro nonzero
      have rest := remSigned_exact a d.toBitVec (by rw [← Bool.not_eq_true, remSigned_by_zero]; exact nonzero)
      rw [rest]
      refine ⟨?_, ?_, ?_⟩
      · cases past : (divSigned a d.toBitVec).2.2
        · rw [divSigned_exact a _ (by rw [← Bool.not_eq_true, divSigned_by_zero]; exact nonzero) past]
          exact .inr (Int.tdiv_mul_add_tmod ..).symm
        · exact .inl rfl
      · rw [Int.natAbs_tmod]; exact Nat.mod_lt _ (by have : d.toBitVec.toInt ≠ 0 := nonzero; omega)
      · rcases Int.le_total 0 a.toInt with up | down
        · exact Int.mul_nonneg (Int.tmod_nonneg _ up) up
        · refine Int.mul_nonneg_of_nonpos_of_nonpos ?_ down
          have := Int.tmod_nonneg (b := d.toBitVec.toInt) (show 0 ≤ -a.toInt by omega)
          rw [Int.neg_tmod] at this; omega
    · rintro ⟨_, below, _⟩ zero
      rw [zero] at below
      exact absurd below (Nat.not_lt_zero _)
  · rw [asked, divUnsigned_by_zero, remUnsigned_by_zero, divSigned_by_zero, remSigned_by_zero, plain]
    exact ⟨fun zero => ⟨zero, zero, zero, zero⟩, fun all => all.1⟩

/-- A division reports an overflow exactly when the divisor is not zero and the exact quotient is past 64 bits. The compiler
    keeps the check exactly for the divisors by which the lowest number's quotient is. That is enough: when any dividend's
    quotient is past 64 bits the lowest number's is too, so where the check is left out no dividend overflows.

    If this is false: the compiler leaves out the check of a division by -1, and the lowest number divided by it goes on as 0
    with no error, or a division that never overflows is guarded against it. -/
theorem overflow_check_exact (a : BitVec 64) (d : Int64) :
    ((divSigned a d.toBitVec).2.2 = true ↔ d.toInt ≠ 0 ∧ ¬Signed 64 (a.toInt.tdiv d.toInt)) ∧
    (mayPass d = true ↔ d.toInt ≠ 0 ∧ ¬Signed 64 ((-2 ^ 63 : Int).tdiv d.toInt)) := by
  have asked : mayPass d = true ↔ d.toBitVec = -1 := by
    rw [mayPass, beq_iff_eq, ← Int64.toBitVec_inj]; rfl
  have fault (x : BitVec 64) : (divSigned x d.toBitVec).2.2 = true ↔ x = BitVec.intMin 64 ∧ d.toBitVec = -1 := by
    rw [divSigned_fault, ne_eq, ← zero_iff]
    constructor
    · exact fun ⟨nonzero, past⟩ => (quotient_past nonzero).mp past
    · intro both
      have nonzero : d.toBitVec ≠ 0 := by rw [both.2]; decide
      exact ⟨nonzero, (quotient_past nonzero).mpr both⟩
  refine ⟨divSigned_fault a d.toBitVec, ?_⟩
  · have lowest := divSigned_fault (BitVec.intMin 64) d.toBitVec
    rw [fault, show (BitVec.intMin 64).toInt = -2 ^ 63 by decide] at lowest
    rw [asked]
    exact ⟨fun one => lowest.mp ⟨rfl, one⟩, fun past => (lowest.mpr past).2⟩

end codegen.DivisorMathProofs
