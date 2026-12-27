/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import checked_math

/-!
  What `+`, `-`, `*`, `intDiv`, `%` and negation answer in every Osprey program, for every pair of operands at every width
  ([ARITH-CHECKED-MATH], [CORRECT-BY-CONSTRUCTION], [MATH-CODE-LLVM]). This file imports `checked_math.lean`, the file from which
  the build of `osprey-codegen` generates the LLVM IR that the compiler puts in the programs. A wrong rule there fails here.
  `make _test_checked_math_proofs` checks it on every CI run.

  Stated, for every width and all operands, signed and unsigned:
  - a fault is reported exactly when the exact answer is past the type, or the divisor is zero;
  - with no fault, the answer is the exact one. `%` answers the exact remainder for every divisor but zero, so the least number by
    `-1` answers 0;
  - the multiplication that wasm32 runs answers what the other targets answer, number and fault.
  No division that LLVM leaves undefined is reached: `llvm_ops.lean` asks for the proof at each one, so `checked_math.lean` does not
  compile without its tests.

  Not proved here:
  - that the compiler calls the right function for an operator and branches on its fault. `arithmetic.rs` and
    `arithmetic/checked.rs` do that by hand (`arithmetic-exact` tests it, on programs that run);
  - the generator (`osprey-lean/src/llvm`), which is not proved. Its own test runs the IR and compares it with exact arithmetic;
  - saturating arithmetic on wasm32, which picks a bound by hand.
  Trusted: Lean, LLVM, and that LLVM's instructions mean what Lean's `BitVec` operations of the same name mean.
-/

namespace codegen.CheckedMathProofs

open codegen.CheckedMath

/-- `n` is a number of the signed type of `w` bits. -/
def Signed (w : Nat) (n : Int) : Prop := -2 ^ (w - 1) ≤ n ∧ n < 2 ^ (w - 1)
/-- `n` is a number of the unsigned type of `w` bits. -/
def Unsigned (w : Nat) (n : Int) : Prop := 0 ≤ n ∧ n < (2 ^ w : Nat)

instance (w : Nat) (n : Int) : Decidable (Signed w n) := inferInstanceAs (Decidable (_ ∧ _))
instance (w : Nat) (n : Int) : Decidable (Unsigned w n) := inferInstanceAs (Decidable (_ ∧ _))

/-! Sums, differences and products -/

theorem addSigned_fault (a b : BitVec w) : (addSigned a b).2 = true ↔ ¬Signed w (a.toInt + b.toInt) := by
  simp only [addSigned, BitVec.saddOverflow, Signed, Bool.or_eq_true, decide_eq_true_eq]; omega
/-- If this is false, an Osprey program can get a wrong sum with no error. -/
theorem addSigned_exact (a b : BitVec w) (ok : (addSigned a b).2 = false) : (addSigned a b).1.toInt = a.toInt + b.toInt :=
  BitVec.toInt_add_of_not_saddOverflow (by simpa [addSigned] using ok)
theorem subSigned_fault (a b : BitVec w) : (subSigned a b).2 = true ↔ ¬Signed w (a.toInt - b.toInt) := by
  simp only [subSigned, BitVec.ssubOverflow, Signed, Bool.or_eq_true, decide_eq_true_eq]; omega
/-- If this is false, an Osprey program can get a wrong difference with no error. -/
theorem subSigned_exact (a b : BitVec w) (ok : (subSigned a b).2 = false) : (subSigned a b).1.toInt = a.toInt - b.toInt :=
  BitVec.toInt_sub_of_not_ssubOverflow (by simpa [subSigned] using ok)
theorem mulSigned_fault (a b : BitVec w) : (mulSigned a b).2 = true ↔ ¬Signed w (a.toInt * b.toInt) := by
  simp only [mulSigned, BitVec.smulOverflow, Signed, Bool.or_eq_true, decide_eq_true_eq]; omega
/-- If this is false, an Osprey program can get a wrong product with no error. -/
theorem mulSigned_exact (a b : BitVec w) (ok : (mulSigned a b).2 = false) : (mulSigned a b).1.toInt = a.toInt * b.toInt :=
  BitVec.toInt_mul_of_not_smulOverflow (by simpa [mulSigned] using ok)

theorem addUnsigned_fault (a b : BitVec w) : (addUnsigned a b).2 = true ↔ ¬Unsigned w (a.toNat + b.toNat) := by
  simp only [addUnsigned, BitVec.uaddOverflow, Unsigned, decide_eq_true_eq]; omega
/-- If this is false, an Osprey program can get a wrong sum of unsigned numbers with no error. -/
theorem addUnsigned_exact (a b : BitVec w) (ok : (addUnsigned a b).2 = false) : (addUnsigned a b).1.toNat = a.toNat + b.toNat :=
  BitVec.toNat_add_of_not_uaddOverflow (by simpa [addUnsigned] using ok)
theorem subUnsigned_fault (a b : BitVec w) : (subUnsigned a b).2 = true ↔ ¬Unsigned w (a.toNat - b.toNat : Int) := by
  have := a.isLt
  simp only [subUnsigned, BitVec.usubOverflow, Unsigned, decide_eq_true_eq]; omega
/-- If this is false, an Osprey program can get a wrong difference of unsigned numbers with no error. -/
theorem subUnsigned_exact (a b : BitVec w) (ok : (subUnsigned a b).2 = false) : ((subUnsigned a b).1.toNat : Int) = a.toNat - b.toNat := by
  have := BitVec.toNat_sub_of_not_usubOverflow (x := a) (y := b) (by simpa [subUnsigned] using ok)
  have h : ¬a.toNat < b.toNat := by simpa [subUnsigned, BitVec.usubOverflow] using ok
  simp only [subUnsigned, this]; omega
theorem mulUnsigned_fault (a b : BitVec w) : (mulUnsigned a b).2 = true ↔ ¬Unsigned w (a.toNat * b.toNat : Nat) := by
  simp only [mulUnsigned, BitVec.umulOverflow, Unsigned, decide_eq_true_eq]
  generalize a.toNat * b.toNat = n
  omega
/-- If this is false, an Osprey program can get a wrong product of unsigned numbers with no error. -/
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

theorem divSigned_by_zero (a b : BitVec w) : (divSigned a b).2.1 = true ↔ b.toInt = 0 := by
  rw [← zero_iff]; unfold divSigned
  split <;> rename_i zero
  · exact ⟨fun _ => zero, fun _ => rfl⟩
  split <;> exact ⟨Bool.noConfusion, fun h => absurd h zero⟩

/-- If this is false, dividing the lowest number by -1 stops the program or answers a wrong number, or a division that has an answer is called an overflow. -/
theorem divSigned_fault (a b : BitVec w) :
    (divSigned a b).2.2 = true ↔ b.toInt ≠ 0 ∧ ¬Signed w (a.toInt.tdiv b.toInt) := by
  rw [ne_eq, ← zero_iff]; unfold divSigned
  split <;> rename_i zero
  · exact ⟨Bool.noConfusion, fun h => absurd zero h.1⟩
  rw [quotient_past zero]
  split <;> rename_i past
  · exact ⟨fun _ => ⟨zero, past⟩, fun _ => rfl⟩
  · exact ⟨Bool.noConfusion, fun h => absurd h.2 past⟩

/-- If this is false, an Osprey program can get a wrong quotient with no error. -/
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

/-- If this is false, an Osprey program can get a wrong quotient of unsigned numbers with no error. -/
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

/-- If this is false, an Osprey program can get a wrong remainder with no error. -/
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

/-- If this is false, an Osprey program can get a wrong remainder of unsigned numbers with no error. -/
theorem remUnsigned_exact (a b : BitVec w) (nonzero : (remUnsigned a b).2 = false) :
    (remUnsigned a b).1.toNat = a.toNat % b.toNat := by
  unfold remUnsigned at *; split at nonzero
  · simp at nonzero
  · rename_i h; rw [dif_neg h]; exact BitVec.toNat_umod

/-! The multiplications that wasm32 runs -/

/-- If this is false, a multiplication in a 32-bit WebAssembly program can answer a wrapped number with no error, or fail when it fits. -/
theorem wraps_iff (a b : BitVec 64) : mulSignedWraps a b (a * b) = true ↔ ¬Signed 64 (a.toInt * b.toInt) := by
  have ha := signed_word a; have hb := signed_word b
  have hp := signed_word (a * b)
  have wrapped := BitVec.toInt_mul a b
  unfold mulSignedWraps
  split
  · rename_i zero; have := (zero_iff b).mp zero; simp [this, Signed]
  rename_i zero
  have nonzero : b.toInt ≠ 0 := fun h => zero ((zero_iff b).mpr h)
  split
  · rename_i past
    have one : b.toInt = -1 := by rw [past.2]; decide
    have product : (a * b).toInt = -2 ^ 63 := by rw [past.1]; decide
    rw [product, one] at wrapped
    rw [one]
    unfold Signed at *
    simp only [true_iff]
    intro inside
    rw [Int.bmod_eq_of_le (by omega) (by omega)] at wrapped
    omega
  · rename_i past
    rw [bne_iff_ne, ne_eq, Decidable.not_iff_not, ← BitVec.toInt_inj]
    show ((a * b).sdiv b).toInt = _ ↔ _
    rw [BitVec.toInt_sdiv_of_ne_or_ne _ _ (Decidable.not_and_iff_or_not.mp past)]
    constructor
    · intro back
      have parts := Int.mul_tdiv_add_tmod (a * b).toInt b.toInt
      rw [back] at parts
      have small : ((a * b).toInt.tmod b.toInt).natAbs < b.toInt.natAbs := by
        rw [Int.natAbs_tmod]; exact Nat.mod_lt _ (by omega)
      have whole : ((2 ^ 64 : Nat) : Int) ∣ (a * b).toInt - a.toInt * b.toInt := by
        rw [wrapped]; exact Int.dvd_bmod_sub_self
      have turned := Int.mul_comm b.toInt a.toInt
      have same : (a * b).toInt - a.toInt * b.toInt = 0 := by
        obtain ⟨k, hk⟩ := whole
        unfold Signed at hb; omega
      rwa [show a.toInt * b.toInt = (a * b).toInt by omega]
    · intro inside
      rw [wrapped, Int.bmod_eq_of_le (by unfold Signed at inside; omega) (by unfold Signed at inside; omega),
        Int.mul_tdiv_cancel _ nonzero]

/-- A word that passes the test is a signed number of 32 bits. -/
theorem half_word {a : BitVec 64} (small : a + 2147483648 < 4294967296) : -2 ^ 31 ≤ a.toInt ∧ a.toInt < 2 ^ 31 := by
  rw [BitVec.lt_def, BitVec.toNat_add] at small
  have := a.isLt
  rw [BitVec.toInt_eq_toNat_cond]
  simp at small ⊢
  split <;> omega

theorem half_product {x y : Int} (hx : -2 ^ 31 ≤ x ∧ x < 2 ^ 31) (hy : -2 ^ 31 ≤ y ∧ y < 2 ^ 31) : Signed 64 (x * y) := by
  have size : (x * y).natAbs ≤ 2 ^ 31 * 2 ^ 31 := by
    rw [Int.natAbs_mul]; exact Nat.mul_le_mul (by omega) (by omega)
  unfold Signed; omega

/-- If this is false, the same multiplication gives one answer in a native program and another in a 32-bit WebAssembly program. -/
theorem mulSignedByParts_same (a b : BitVec 64) : mulSignedByParts a b = mulSigned a b := by
  have fault := mulSigned_fault a b
  unfold mulSignedByParts
  simp only
  split
  · rename_i small
    have inside := half_product (half_word small.1) (half_word small.2)
    refine Prod.ext rfl ?_
    show false = (mulSigned a b).2
    rw [eq_comm, Bool.eq_false_iff, ne_eq, fault]; exact fun out => out inside
  · refine Prod.ext rfl ?_
    show mulSignedWraps a b (a * b) = (mulSigned a b).2
    rw [Bool.eq_iff_iff, wraps_iff, fault]

/-- If this is false, an unsigned multiplication in a 32-bit WebAssembly program can answer a wrapped number with no error, or fail when it fits. -/
theorem unsigned_wraps_iff (a b : BitVec 64) : mulUnsignedWraps a b (a * b) = true ↔ ¬Unsigned 64 (a.toNat * b.toNat : Nat) := by
  have ha := a.isLt; have hb := b.isLt
  have wrapped := BitVec.toNat_mul a b
  unfold mulUnsignedWraps
  split
  · rename_i zero; simp [zero, Unsigned]
  · rename_i zero
    have positive : 0 < b.toNat := Nat.pos_of_ne_zero fun h => zero (BitVec.eq_of_toNat_eq (by simpa using h))
    rw [bne_iff_ne, ne_eq, Decidable.not_iff_not, ← BitVec.toNat_inj]
    show ((a * b).udiv b).toNat = _ ↔ _
    rw [BitVec.udiv_eq, BitVec.toNat_udiv, wrapped]
    unfold Unsigned
    constructor
    · intro back
      have := Nat.div_add_mod (a.toNat * b.toNat % 2 ^ 64) b.toNat
      have := Nat.mod_lt (a.toNat * b.toNat % 2 ^ 64) positive
      have := Nat.div_add_mod (a.toNat * b.toNat) (2 ^ 64)
      have := Nat.mul_comm a.toNat b.toNat
      rw [back] at *
      omega
    · intro inside
      rw [Nat.mod_eq_of_lt (by omega), Nat.mul_div_cancel _ positive]

/-- If this is false, the same unsigned multiplication gives one answer in a native program and another in a 32-bit WebAssembly program. -/
theorem mulUnsignedByParts_same (a b : BitVec 64) : mulUnsignedByParts a b = mulUnsigned a b := by
  have fault := mulUnsigned_fault a b
  unfold mulUnsignedByParts
  simp only
  split
  · rename_i small
    have bound : a.toNat * b.toNat ≤ (2 ^ 32 - 1) * (2 ^ 32 - 1) := by
      have h1 := BitVec.lt_def.mp small.1; have h2 := BitVec.lt_def.mp small.2
      exact Nat.mul_le_mul (by simp at h1; omega) (by simp at h2; omega)
    refine Prod.ext rfl ?_
    show false = (mulUnsigned a b).2
    rw [eq_comm, Bool.eq_false_iff, ne_eq, fault]; unfold Unsigned; omega
  · refine Prod.ext rfl ?_
    show mulUnsignedWraps a b (a * b) = (mulUnsigned a b).2
    rw [Bool.eq_iff_iff, unsigned_wraps_iff, fault]

end codegen.CheckedMathProofs
