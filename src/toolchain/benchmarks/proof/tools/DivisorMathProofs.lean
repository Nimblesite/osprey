/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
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

/-- `x / 0` and `x % 0` keep their check, and no other divisor pays for one: what the compiler decides from the divisor alone is
    what each of the four divisions reports when it runs, whatever the dividend.

    If this is false: the compiler leaves out the check of a divisor that is zero, and the program goes on with an answer that
    is not there, or it guards against an error that cannot happen. -/
theorem zero_check_exact (a : BitVec 64) (d : Int64) :
    (divSigned a d.toBitVec).2.1 = mayBeZero d ∧ (divUnsigned a d.toBitVec).2 = mayBeZero d ∧
    (remSigned a d.toBitVec).2 = mayBeZero d ∧ (remUnsigned a d.toBitVec).2 = mayBeZero d := by
  have asked : mayBeZero d = true ↔ d = 0 := by simp [mayBeZero]
  refine ⟨?_, ?_, ?_, ?_⟩ <;> rw [Bool.eq_iff_iff, asked]
  · rw [divSigned_by_zero, zero_word]
  · rw [divUnsigned_by_zero, zero_word_unsigned]
  · rw [remSigned_by_zero, zero_word]
  · rw [remUnsigned_by_zero, zero_word_unsigned]

/-- A division whose quotient can be past the type keeps its check, and no other pays for one: no dividend overflows where the
    check is left out, and where it is kept the lowest number does.

    If this is false: the compiler leaves out the check of a division by -1, and the lowest number divided by it goes on as 0
    with no error, or a division that never overflows is guarded against it. -/
theorem overflow_check_exact (a : BitVec 64) (d : Int64) :
    ((divSigned a d.toBitVec).2.2 = true → mayPass d = true) ∧
    (divSigned (BitVec.intMin 64) d.toBitVec).2.2 = mayPass d := by
  have asked : mayPass d = true ↔ d.toBitVec = -1 := by
    rw [mayPass, beq_iff_eq, ← Int64.toBitVec_inj]; rfl
  have fault (x : BitVec 64) : (divSigned x d.toBitVec).2.2 = true ↔ x = BitVec.intMin 64 ∧ d.toBitVec = -1 := by
    rw [divSigned_fault, ne_eq, ← zero_iff]
    constructor
    · exact fun ⟨nonzero, past⟩ => (quotient_past nonzero).mp past
    · intro both
      have nonzero : d.toBitVec ≠ 0 := by rw [both.2]; decide
      exact ⟨nonzero, (quotient_past nonzero).mpr both⟩
  exact ⟨fun fails => asked.mpr ((fault a).mp fails).2, by rw [Bool.eq_iff_iff, fault, asked]; simp⟩

end codegen.DivisorMathProofs
