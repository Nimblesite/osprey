/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import checked_math
import CheckedMathProofs
/-!
[ARITH-CHECKED-MATH] When the generated arithmetic answers, the answer is right, and when it reports a fault there was no
right answer to give. Each statement compares what one function of `checked_math.lean` returns with the whole numbers: it
does not say which test the function makes, so a function that made another test would have to be just as right.

Stated: for every pair of operands at every width. An operation reports no fault exactly when the number it returns is the
sum, the difference, the product, the quotient or the remainder. Quotient and remainder are given by what they are for:
`a = q * b + r`, with `r` smaller than `b` and never of the other sign than `a`. No `q` and `r` do that when `b` is zero.

Not covered: the generator that writes the LLVM IR, LLVM, and `arithmetic/checked.rs`, which picks the function for each
operator and branches on its fault.
-/
namespace codegen.ExactArithmeticProofs
open codegen.CheckedMath codegen.CheckedMathProofs

/-- If this is false, an Osprey program can get a wrong sum with no error, or an error for a sum that was right. -/
theorem addSigned_right_iff (a b : BitVec w) :
    (addSigned a b).2 = false ↔ (addSigned a b).1.toInt = a.toInt + b.toInt :=
  ⟨addSigned_exact a b, fun right => Bool.eq_false_iff.mpr fun fault =>
    (addSigned_fault a b).mp fault (right ▸ signed_word _)⟩

/-- If this is false, an Osprey program can get a wrong difference with no error, or an error for a difference that was right. -/
theorem subSigned_right_iff (a b : BitVec w) :
    (subSigned a b).2 = false ↔ (subSigned a b).1.toInt = a.toInt - b.toInt :=
  ⟨subSigned_exact a b, fun right => Bool.eq_false_iff.mpr fun fault =>
    (subSigned_fault a b).mp fault (right ▸ signed_word _)⟩

/-- If this is false, an Osprey program can get a wrong product with no error, or an error for a product that was right. -/
theorem mulSigned_right_iff (a b : BitVec w) :
    (mulSigned a b).2 = false ↔ (mulSigned a b).1.toInt = a.toInt * b.toInt :=
  ⟨mulSigned_exact a b, fun right => Bool.eq_false_iff.mpr fun fault =>
    (mulSigned_fault a b).mp fault (right ▸ signed_word _)⟩

theorem unsigned_word (a : BitVec w) : Unsigned w (a.toNat : Int) := by
  have := a.isLt
  refine ⟨by omega, ?_⟩
  exact_mod_cast this

/-- If this is false, an Osprey program can get a wrong sum of unsigned numbers with no error, or an error for a sum of unsigned numbers that was right. -/
theorem addUnsigned_right_iff (a b : BitVec w) :
    (addUnsigned a b).2 = false ↔ (addUnsigned a b).1.toNat = a.toNat + b.toNat :=
  ⟨addUnsigned_exact a b, fun right => Bool.eq_false_iff.mpr fun fault =>
    (addUnsigned_fault a b).mp fault (by exact_mod_cast right ▸ unsigned_word (addUnsigned a b).1)⟩

/-- If this is false, an Osprey program can get a wrong difference of unsigned numbers with no error, or an error for a difference of unsigned numbers that was right. -/
theorem subUnsigned_right_iff (a b : BitVec w) :
    (subUnsigned a b).2 = false ↔ ((subUnsigned a b).1.toNat : Int) = a.toNat - b.toNat :=
  ⟨subUnsigned_exact a b, fun right => Bool.eq_false_iff.mpr fun fault =>
    (subUnsigned_fault a b).mp fault (right ▸ unsigned_word _)⟩

/-- If this is false, an Osprey program can get a wrong product of unsigned numbers with no error, or an error for a product of unsigned numbers that was right. -/
theorem mulUnsigned_right_iff (a b : BitVec w) :
    (mulUnsigned a b).2 = false ↔ (mulUnsigned a b).1.toNat = a.toNat * b.toNat :=
  ⟨mulUnsigned_exact a b, fun right => Bool.eq_false_iff.mpr fun fault =>
    (mulUnsigned_fault a b).mp fault (right ▸ unsigned_word _)⟩

/-- `q` and `r` are quotient and remainder of `a` by `b`: together they make `a`, `r` is smaller than `b`, and has the
    sign of `a` when it has one. -/
def Divides (a b q r : Int) : Prop := a = q * b + r ∧ r.natAbs < b.natAbs ∧ 0 ≤ r * a

theorem truncated_divides (a : Int) {b : Int} (nonzero : b ≠ 0) : Divides a b (a.tdiv b) (a.tmod b) := by
  refine ⟨by rw [Int.mul_comm]; exact (Int.mul_tdiv_add_tmod a b).symm, ?_, ?_⟩
  · rw [Int.natAbs_tmod]; exact Nat.mod_lt _ (Int.natAbs_pos.mpr nonzero)
  · rcases Int.le_total 0 a with up | down
    · exact Int.mul_nonneg (Int.tmod_nonneg b up) up
    · have : 0 ≤ (-a).tmod b := Int.tmod_nonneg b (by omega)
      rw [Int.neg_tmod] at this
      exact Int.mul_nonneg_of_nonpos_of_nonpos (by omega) down

/-- If this is false, an Osprey program can get a wrong quotient with no error, or an error for a quotient that was right. -/
theorem divSigned_right_iff (a b : BitVec w) :
    ((divSigned a b).2.1 = false ∧ (divSigned a b).2.2 = false) ↔
      ∃ r, Divides a.toInt b.toInt (divSigned a b).1.toInt r := by
  constructor
  · rintro ⟨nonzero, ok⟩
    have : b.toInt ≠ 0 := fun zero => by
      rw [(divSigned_by_zero a b).mpr zero] at nonzero; exact absurd nonzero (by decide)
    rw [divSigned_exact a b nonzero ok]
    exact ⟨_, truncated_divides _ this⟩
  · rintro ⟨r, whole, small, _⟩
    have nonzero : (divSigned a b).2.1 = false := Bool.eq_false_iff.mpr fun fault => by
      rw [(divSigned_by_zero a b).mp fault] at small; exact absurd small (by simp)
    refine ⟨nonzero, Bool.eq_false_iff.mpr fun fault => ?_⟩
    have ⟨nonzero, past⟩ := (divSigned_fault a b).mp fault
    have nonzero : b ≠ 0 := fun zero => nonzero ((zero_iff b).mp zero)
    have ⟨least, one⟩ := (quotient_past nonzero).mp past
    have fits := (signed_word (divSigned a b).1).2
    have lowest := least_toInt (some_bits nonzero)
    rw [← least] at lowest
    have one : b.toInt = -1 := one ▸ minus_one (some_bits nonzero)
    rw [one] at whole small
    omega

/-- If this is false, an Osprey program can get a wrong remainder with no error, or an error for a remainder that was right. -/
theorem remSigned_right_iff (a b : BitVec w) :
    (remSigned a b).2 = false ↔ ∃ q, Divides a.toInt b.toInt q (remSigned a b).1.toInt := by
  constructor
  · intro nonzero
    have : b.toInt ≠ 0 := fun zero => by
      rw [(remSigned_by_zero a b).mpr zero] at nonzero; exact absurd nonzero (by decide)
    rw [remSigned_exact a b nonzero]
    exact ⟨_, truncated_divides _ this⟩
  · rintro ⟨q, _, small, _⟩
    exact Bool.eq_false_iff.mpr fun fault => by
      rw [(remSigned_by_zero a b).mp fault] at small; exact absurd small (by simp)

/-- If this is false, an Osprey program can get a wrong quotient of unsigned numbers with no error, or an error for a quotient of unsigned numbers that was right. -/
theorem divUnsigned_right_iff (a b : BitVec w) :
    (divUnsigned a b).2 = false ↔ ∃ r, a.toNat = (divUnsigned a b).1.toNat * b.toNat + r ∧ r < b.toNat := by
  constructor
  · intro nonzero
    have : b.toNat ≠ 0 := fun zero => by
      rw [(divUnsigned_by_zero a b).mpr zero] at nonzero; exact absurd nonzero (by decide)
    rw [divUnsigned_exact a b nonzero]
    exact ⟨a.toNat % b.toNat, (Nat.div_add_mod' _ _).symm, Nat.mod_lt _ (Nat.pos_of_ne_zero this)⟩
  · rintro ⟨r, _, small⟩
    exact Bool.eq_false_iff.mpr fun fault => by
      rw [(divUnsigned_by_zero a b).mp fault] at small; exact absurd small (Nat.not_lt_zero r)

/-- If this is false, an Osprey program can get a wrong remainder of unsigned numbers with no error, or an error for a remainder of unsigned numbers that was right. -/
theorem remUnsigned_right_iff (a b : BitVec w) :
    (remUnsigned a b).2 = false ↔
      ∃ q, a.toNat = q * b.toNat + (remUnsigned a b).1.toNat ∧ (remUnsigned a b).1.toNat < b.toNat := by
  constructor
  · intro nonzero
    have : b.toNat ≠ 0 := fun zero => by
      rw [(remUnsigned_by_zero a b).mpr zero] at nonzero; exact absurd nonzero (by decide)
    rw [remUnsigned_exact a b nonzero]
    exact ⟨a.toNat / b.toNat, (Nat.div_add_mod' _ _).symm, Nat.mod_lt _ (Nat.pos_of_ne_zero this)⟩
  · rintro ⟨q, _, small⟩
    exact Bool.eq_false_iff.mpr fun fault => by
      rw [(remUnsigned_by_zero a b).mp fault] at small; exact absurd small (Nat.not_lt_zero _)

end codegen.ExactArithmeticProofs
