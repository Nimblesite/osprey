/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import checked_math
import CheckedMathFacts

/-!
  When a signed division overflows, at every width, and what the 64-bit multiplications that wasm32 runs answer
  ([ARITH-CHECKED-MATH], [CORRECT-BY-CONSTRUCTION], [MATH-CODE-LLVM]). This file imports `checked_math.lean`, the file from which
  the build of `osprey-codegen` generates the LLVM IR that the compiler puts in the programs. A wrong rule there fails here.
  `make _test_checked_math_proofs` checks it on every CI run.

  Stated, for all operands:
  - a signed division reports an overflow exactly when the divisor is not zero and the exact quotient is past the type;
  - the multiplications that wasm32 runs, signed and unsigned, answer what the other targets answer, number and fault.
  That each operation's answer is right when it reports no fault is in `ExactArithmeticProofs.lean`.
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

export codegen.CheckedMathFacts (Signed Unsigned addSigned_fault addSigned_exact subSigned_fault subSigned_exact
  mulSigned_fault mulSigned_exact addUnsigned_fault addUnsigned_exact subUnsigned_fault subUnsigned_exact
  mulUnsigned_fault mulUnsigned_exact signed_word zero_iff some_bits minus_one least_toInt quotient_past
  divSigned_by_zero divSigned_exact divUnsigned_by_zero divUnsigned_exact remSigned_by_zero remSigned_exact
  remUnsigned_by_zero remUnsigned_exact)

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
private theorem half_word {a : BitVec 64} (small : a + 2147483648 < 4294967296) : -2 ^ 31 ≤ a.toInt ∧ a.toInt < 2 ^ 31 := by
  rw [BitVec.lt_def, BitVec.toNat_add] at small
  have := a.isLt
  rw [BitVec.toInt_eq_toNat_cond]
  simp at small ⊢
  split <;> omega

private theorem half_product {x y : Int} (hx : -2 ^ 31 ≤ x ∧ x < 2 ^ 31) (hy : -2 ^ 31 ≤ y ∧ y < 2 ^ 31) : Signed 64 (x * y) := by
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
