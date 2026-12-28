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

/-- `x / 0` and `x % 0` keep their check, and no other divisor pays for one. The compiler decides from the divisor alone, and
    says yes for zero and for nothing else. When the program runs, each of the four divisions reports exactly that divisor,
    whatever the dividend.

    If this is false: the compiler leaves out the check of a divisor that is zero, and the program goes on with an answer that
    is not there, or it guards against an error that cannot happen. -/
theorem zero_check_exact (a : BitVec 64) (d : Int64) :
    (mayBeZero d = true ↔ d.toInt = 0) ∧
    ((divSigned a d.toBitVec).2.1 = true ↔ d.toInt = 0) ∧ ((divUnsigned a d.toBitVec).2 = true ↔ d.toInt = 0) ∧
    ((remSigned a d.toBitVec).2 = true ↔ d.toInt = 0) ∧ ((remUnsigned a d.toBitVec).2 = true ↔ d.toInt = 0) := by
  have zero : d.toInt = 0 ↔ d = 0 := zero_word d
  rw [zero, divSigned_by_zero, divUnsigned_by_zero, remSigned_by_zero, remUnsigned_by_zero, zero_word, zero_word_unsigned]
  exact ⟨by simp [mayBeZero], Iff.rfl, Iff.rfl, Iff.rfl, Iff.rfl⟩

/-- A division reports an overflow exactly when the divisor is not zero and the exact quotient is past 64 bits. The compiler
    keeps the check exactly for the divisors by which some dividend's quotient is, which is the lowest number's when any is, so
    where the check is left out no dividend overflows.

    If this is false: the compiler leaves out the check of a division by -1, and the lowest number divided by it goes on as 0
    with no error, or a division that never overflows is guarded against it. -/
theorem overflow_check_exact (a : BitVec 64) (d : Int64) :
    ((divSigned a d.toBitVec).2.2 = true ↔ d.toInt ≠ 0 ∧ ¬Signed 64 (a.toInt.tdiv d.toInt)) ∧
    (mayPass d = true ↔ d.toInt ≠ 0 ∧ ¬Signed 64 ((-2 ^ 63 : Int).tdiv d.toInt)) ∧
    ((divSigned a d.toBitVec).2.2 = false ∨ mayPass d = true) := by
  have asked : mayPass d = true ↔ d.toBitVec = -1 := by
    rw [mayPass, beq_iff_eq, ← Int64.toBitVec_inj]; rfl
  have fault (x : BitVec 64) : (divSigned x d.toBitVec).2.2 = true ↔ x = BitVec.intMin 64 ∧ d.toBitVec = -1 := by
    rw [divSigned_fault, ne_eq, ← zero_iff]
    constructor
    · exact fun ⟨nonzero, past⟩ => (quotient_past nonzero).mp past
    · intro both
      have nonzero : d.toBitVec ≠ 0 := by rw [both.2]; decide
      exact ⟨nonzero, (quotient_past nonzero).mpr both⟩
  refine ⟨divSigned_fault a d.toBitVec, ?_, ?_⟩
  · have lowest := divSigned_fault (BitVec.intMin 64) d.toBitVec
    rw [fault, show (BitVec.intMin 64).toInt = -2 ^ 63 by decide] at lowest
    rw [asked]
    exact ⟨fun one => lowest.mp ⟨rfl, one⟩, fun past => (lowest.mpr past).2⟩
  · cases fails : (divSigned a d.toBitVec).2.2 with
    | false => exact .inl rfl
    | true => exact .inr (asked.mpr ((fault a).mp fails).2)

end codegen.DivisorMathProofs
