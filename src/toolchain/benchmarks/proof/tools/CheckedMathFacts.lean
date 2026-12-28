/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: it holds only steps of proofs, and no proof that two agents have signed stands on them
   ([PROOF-GUARD-SIGNED]). -/
import checked_math

/-!
  The steps that the theorems about `checked_math.lean` share ([ARITH-CHECKED-MATH]). None of them is a claim: most read one
  definition back, and count for nothing. `CheckedMathProofs`, `ExactArithmeticProofs` and `DivisorMathProofs` say what holds.
-/

namespace codegen.CheckedMathFacts

open codegen.CheckedMath

/-- `n` is a number of the signed type of `w` bits. -/
def Signed (w : Nat) (n : Int) : Prop := -2 ^ (w - 1) ≤ n ∧ n < 2 ^ (w - 1)
/-- `n` is a number of the unsigned type of `w` bits. -/
def Unsigned (w : Nat) (n : Int) : Prop := 0 ≤ n ∧ n < (2 ^ w : Nat)

instance (w : Nat) (n : Int) : Decidable (Signed w n) := inferInstanceAs (Decidable (_ ∧ _))
instance (w : Nat) (n : Int) : Decidable (Unsigned w n) := inferInstanceAs (Decidable (_ ∧ _))

/-- What a program gets: the number that `read` finds in the word, or nothing when the fault is reported. -/
def answer (read : BitVec w → Int) (result : BitVec w × Bool) : Option Int :=
  if result.2 then none else some (read result.1)

def signed (a : BitVec w) : Int := a.toInt
def unsigned (a : BitVec w) : Int := a.toNat

theorem answer_iff {read : BitVec w → Int} {result : BitVec w × Bool} {fits : Int → Prop} {exact n : Int}
    (fault : result.2 = true ↔ ¬fits exact) (right : result.2 = false → read result.1 = exact) :
    answer read result = some n ↔ fits n ∧ n = exact := by
  unfold answer
  cases ok : result.2
  · have fine : fits exact := Classical.not_not.mp fun no => by rw [fault.mpr no] at ok; cases ok
    simp only [Bool.false_eq_true, if_false, Option.some.injEq, right ok]
    exact ⟨fun same => same ▸ ⟨fine, rfl⟩, fun ⟨_, same⟩ => same.symm⟩
  · simp only [if_true, reduceCtorEq, false_iff, not_and]
    exact fun fine same => fault.mp ok (same ▸ fine)

/-! Sums, differences and products -/

theorem addSigned_fault (a b : BitVec w) : (addSigned a b).2 = true ↔ ¬Signed w (a.toInt + b.toInt) := by
  simp only [addSigned, BitVec.saddOverflow, Signed, Bool.or_eq_true, decide_eq_true_eq]; omega
theorem addSigned_exact (a b : BitVec w) (ok : (addSigned a b).2 = false) : (addSigned a b).1.toInt = a.toInt + b.toInt :=
  BitVec.toInt_add_of_not_saddOverflow (by simpa [addSigned] using ok)
theorem subSigned_fault (a b : BitVec w) : (subSigned a b).2 = true ↔ ¬Signed w (a.toInt - b.toInt) := by
  simp only [subSigned, BitVec.ssubOverflow, Signed, Bool.or_eq_true, decide_eq_true_eq]; omega
theorem subSigned_exact (a b : BitVec w) (ok : (subSigned a b).2 = false) : (subSigned a b).1.toInt = a.toInt - b.toInt :=
  BitVec.toInt_sub_of_not_ssubOverflow (by simpa [subSigned] using ok)
theorem mulSigned_fault (a b : BitVec w) : (mulSigned a b).2 = true ↔ ¬Signed w (a.toInt * b.toInt) := by
  simp only [mulSigned, BitVec.smulOverflow, Signed, Bool.or_eq_true, decide_eq_true_eq]; omega
theorem mulSigned_exact (a b : BitVec w) (ok : (mulSigned a b).2 = false) : (mulSigned a b).1.toInt = a.toInt * b.toInt :=
  BitVec.toInt_mul_of_not_smulOverflow (by simpa [mulSigned] using ok)

theorem addUnsigned_fault (a b : BitVec w) : (addUnsigned a b).2 = true ↔ ¬Unsigned w (a.toNat + b.toNat) := by
  simp only [addUnsigned, BitVec.uaddOverflow, Unsigned, decide_eq_true_eq]; omega
theorem addUnsigned_exact (a b : BitVec w) (ok : (addUnsigned a b).2 = false) : (addUnsigned a b).1.toNat = a.toNat + b.toNat :=
  BitVec.toNat_add_of_not_uaddOverflow (by simpa [addUnsigned] using ok)
theorem subUnsigned_fault (a b : BitVec w) : (subUnsigned a b).2 = true ↔ ¬Unsigned w (a.toNat - b.toNat : Int) := by
  have := a.isLt
  simp only [subUnsigned, BitVec.usubOverflow, Unsigned, decide_eq_true_eq]; omega
theorem subUnsigned_exact (a b : BitVec w) (ok : (subUnsigned a b).2 = false) : ((subUnsigned a b).1.toNat : Int) = a.toNat - b.toNat := by
  have := BitVec.toNat_sub_of_not_usubOverflow (x := a) (y := b) (by simpa [subUnsigned] using ok)
  have h : ¬a.toNat < b.toNat := by simpa [subUnsigned, BitVec.usubOverflow] using ok
  simp only [subUnsigned, this]; omega
theorem mulUnsigned_fault (a b : BitVec w) : (mulUnsigned a b).2 = true ↔ ¬Unsigned w (a.toNat * b.toNat : Nat) := by
  simp only [mulUnsigned, BitVec.umulOverflow, Unsigned, decide_eq_true_eq]
  generalize a.toNat * b.toNat = n
  omega
theorem mulUnsigned_exact (a b : BitVec w) (ok : (mulUnsigned a b).2 = false) : (mulUnsigned a b).1.toNat = a.toNat * b.toNat :=
  BitVec.toNat_mul_of_not_umulOverflow (by simpa [mulUnsigned] using ok)

/-! Division -/

theorem signed_word (a : BitVec w) : Signed w a.toInt := ⟨BitVec.le_toInt a, BitVec.toInt_lt⟩

theorem zero_iff (b : BitVec w) : b = 0 ↔ b.toInt = 0 := by
  rw [← BitVec.toInt_inj]; simp

theorem some_bits {b : BitVec w} (nonzero : b ≠ 0) : 0 < w := by
  cases w with
  | zero => exact absurd (BitVec.eq_nil b |>.trans (BitVec.eq_nil 0).symm) nonzero
  | succ n => exact Nat.succ_pos n

theorem minus_one (hw : 0 < w) : (-1 : BitVec w).toInt = -1 := by
  have := @BitVec.toInt_allOnes w
  rw [show (-1 : BitVec w) = BitVec.allOnes w from BitVec.neg_one_eq_allOnes, this, if_pos hw]

theorem least_toInt (hw : 0 < w) : (BitVec.intMin w).toInt = -2 ^ (w - 1) := by
  rw [BitVec.toInt_intMin, Nat.mod_eq_of_lt (Nat.pow_lt_pow_right (by decide) (by omega))]; simp

/-- The one quotient past the type is the least number by `-1`. -/
theorem quotient_past {a b : BitVec w} (nonzero : b ≠ 0) :
    ¬Signed w (a.toInt.tdiv b.toInt) ↔ a = BitVec.intMin w ∧ b = -1 := by
  have hw := some_bits nonzero
  constructor
  · intro past
    refine Decidable.byContradiction fun other => past ?_
    rw [← BitVec.toInt_sdiv_of_ne_or_ne a b (Decidable.not_and_iff_or_not.mp other)]
    exact signed_word _
  · rintro ⟨rfl, rfl⟩ inside
    rw [least_toInt hw, minus_one hw, Int.tdiv_neg, Int.tdiv_one, Int.neg_neg] at inside
    exact Int.lt_irrefl _ inside.2

theorem divSigned_fault (a b : BitVec w) :
    (divSigned a b).2.2 = true ↔ b.toInt ≠ 0 ∧ ¬Signed w (a.toInt.tdiv b.toInt) := by
  rw [ne_eq, ← zero_iff]; unfold divSigned
  split <;> rename_i zero
  · exact ⟨Bool.noConfusion, fun h => absurd zero h.1⟩
  rw [quotient_past zero]
  split <;> rename_i past
  · exact ⟨fun _ => ⟨zero, past⟩, fun _ => rfl⟩
  · exact ⟨Bool.noConfusion, fun h => absurd h.2 past⟩

theorem divSigned_by_zero (a b : BitVec w) : (divSigned a b).2.1 = true ↔ b.toInt = 0 := by
  rw [← zero_iff]; unfold divSigned
  split <;> rename_i zero
  · exact ⟨fun _ => zero, fun _ => rfl⟩
  split <;> exact ⟨Bool.noConfusion, fun h => absurd h zero⟩

theorem divSigned_exact (a b : BitVec w) (nonzero : (divSigned a b).2.1 = false) (ok : (divSigned a b).2.2 = false) :
    (divSigned a b).1.toInt = a.toInt.tdiv b.toInt := by
  unfold divSigned at *
  split at ok
  · simp_all
  split at ok
  · simp at ok
  · rename_i zero past
    rw [dif_neg zero, dif_neg past]
    exact BitVec.toInt_sdiv_of_ne_or_ne a b (Decidable.not_and_iff_or_not.mp past)

theorem divUnsigned_by_zero (a b : BitVec w) : (divUnsigned a b).2 = true ↔ b.toNat = 0 := by
  rw [show b.toNat = 0 ↔ b = 0 by rw [← BitVec.toNat_inj]; simp]
  unfold divUnsigned; split <;> rename_i zero
  · exact ⟨fun _ => zero, fun _ => rfl⟩
  · exact ⟨Bool.noConfusion, fun h => absurd h zero⟩

theorem divUnsigned_exact (a b : BitVec w) (nonzero : (divUnsigned a b).2 = false) :
    (divUnsigned a b).1.toNat = a.toNat / b.toNat := by
  unfold divUnsigned at *; split at nonzero
  · simp at nonzero
  · rename_i h; rw [dif_neg h]; exact BitVec.toNat_udiv

theorem remSigned_by_zero (a b : BitVec w) : (remSigned a b).2 = true ↔ b.toInt = 0 := by
  rw [← zero_iff]; unfold remSigned
  split <;> rename_i zero
  · exact ⟨fun _ => zero, fun _ => rfl⟩
  split <;> exact ⟨Bool.noConfusion, fun h => absurd h zero⟩

theorem remSigned_exact (a b : BitVec w) (nonzero : (remSigned a b).2 = false) :
    (remSigned a b).1.toInt = a.toInt.tmod b.toInt := by
  unfold remSigned at *
  split at nonzero
  · simp at nonzero
  rename_i zero
  rw [dif_neg zero]
  split
  · rename_i one
    rw [one, minus_one (some_bits zero)]; simp
  · exact BitVec.toInt_srem a b

theorem remUnsigned_by_zero (a b : BitVec w) : (remUnsigned a b).2 = true ↔ b.toNat = 0 := by
  rw [show b.toNat = 0 ↔ b = 0 by rw [← BitVec.toNat_inj]; simp]
  unfold remUnsigned; split <;> rename_i zero
  · exact ⟨fun _ => zero, fun _ => rfl⟩
  · exact ⟨Bool.noConfusion, fun h => absurd h zero⟩

theorem remUnsigned_exact (a b : BitVec w) (nonzero : (remUnsigned a b).2 = false) :
    (remUnsigned a b).1.toNat = a.toNat % b.toNat := by
  unfold remUnsigned at *; split at nonzero
  · simp at nonzero
  · rename_i h; rw [dif_neg h]; exact BitVec.toNat_umod

end codegen.CheckedMathFacts
