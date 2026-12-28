/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/-!
  Facts about 64-bit signed words that the proofs of generated code share: what `+`, `-`, `*` and `/` on
  `Int64` are as plain integers, and the three tests that say whether an exact sum, difference or product
  is an `int`. `IntervalMathProofs.lean` and `FoldMathProofs.lean` import this file; each ties the tests
  to the definitions that ship.
-/

namespace Int64Facts

/-- `n` is an `int`. -/
def Fits (n : Int) : Prop := -2 ^ 63 ≤ n ∧ n < 2 ^ 63

theorem fits (a : Int64) : Fits a.toInt := by
  have := a.le_toInt; have := a.toInt_lt
  unfold Fits; omega

theorem bmod_fits {n : Int} (h : Fits n) : n.bmod (2 ^ 64) = n := by
  unfold Fits at h
  apply Int.bmod_eq_of_le <;> omega

theorem toInt_add {a b : Int64} (h : Fits (a.toInt + b.toInt)) : (a + b).toInt = a.toInt + b.toInt := by
  rw [Int64.toInt_add, bmod_fits h]

theorem toInt_sub {a b : Int64} (h : Fits (a.toInt - b.toInt)) : (a - b).toInt = a.toInt - b.toInt := by
  rw [Int64.toInt_sub, bmod_fits h]

theorem toInt_mul {a b : Int64} (h : Fits (a.toInt * b.toInt)) : (a * b).toInt = a.toInt * b.toInt := by
  rw [Int64.toInt_mul, bmod_fits h]

theorem lowest_toInt : (-9223372036854775808 : Int64).toInt = -2 ^ 63 := by decide
theorem highest_toInt : (9223372036854775807 : Int64).toInt = 2 ^ 63 - 1 := by decide
theorem zero_toInt : (0 : Int64).toInt = 0 := by decide
theorem one_toInt : (1 : Int64).toInt = 1 := by decide

theorem eq_toInt {a b : Int64} : a = b ↔ a.toInt = b.toInt := Int64.toInt_inj.symm

/-- The test for a sum: true exactly when `a + b` is an `int`. -/
theorem sum_check (a b : Int64) :
    (if b < 0 then decide (a >= -9223372036854775808 - b) else decide (a <= 9223372036854775807 - b)) = true
      ↔ Fits (a.toInt + b.toInt) := by
  have ha := fits a; have hb := fits b
  unfold Fits at *
  split <;> rename_i h <;> rw [Int64.lt_iff_toInt_lt, zero_toInt] at h
  · rw [decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, toInt_sub, lowest_toInt]
    · omega
    · rw [lowest_toInt]; unfold Fits; omega
  · rw [decide_eq_true_iff, Int64.le_iff_toInt_le, toInt_sub, highest_toInt]
    · omega
    · rw [highest_toInt]; unfold Fits; omega

/-- The test for a difference: true exactly when `a - b` is an `int`. -/
theorem difference_check (a b : Int64) :
    (if b < 0 then decide (a <= 9223372036854775807 + b) else decide (a >= -9223372036854775808 + b)) = true
      ↔ Fits (a.toInt - b.toInt) := by
  have ha := fits a; have hb := fits b
  unfold Fits at *
  split <;> rename_i h <;> rw [Int64.lt_iff_toInt_lt, zero_toInt] at h
  · rw [decide_eq_true_iff, Int64.le_iff_toInt_le, toInt_add, highest_toInt]
    · omega
    · rw [highest_toInt]; unfold Fits; omega
  · rw [decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, toInt_add, lowest_toInt]
    · omega
    · rw [lowest_toInt]; unfold Fits; omega

/-- A quotient by anything but `-1` is an `int`. -/
theorem tdiv_fits {n d : Int} (hn : Fits n) (hd : d ≠ -1) : Fits (n.tdiv d) := by
  unfold Fits at *
  by_cases zero : d = 0
  · subst zero; simp
  by_cases one : d = 1
  · subst one; simpa using hn
  have two : 2 ≤ d.natAbs := by omega
  have bound : (n.tdiv d).natAbs ≤ 2 ^ 62 := by
    rw [Int.natAbs_tdiv]
    calc n.natAbs / d.natAbs ≤ n.natAbs / 2 := Nat.div_le_div_left two (by omega)
      _ ≤ 2 ^ 62 := by omega
  omega

theorem toInt_div {a b : Int64} (h : b.toInt ≠ -1) : (a / b).toInt = a.toInt.tdiv b.toInt := by
  rw [Int64.toInt_div, bmod_fits (tdiv_fits (fits a) h)]

/-- The test for a product: true exactly when `a * b` is an `int`. Dividing the wrapped product gives `b` back. -/
theorem product_check (a b : Int64) :
    (if a == 0 then true else if a == -1 then b != -9223372036854775808 else a * b / a == b) = true
      ↔ Fits (a.toInt * b.toInt) := by
  have ha := fits a; have hb := fits b
  split
  · rename_i h
    have : a.toInt = 0 := by rw [beq_iff_eq] at h; rw [h]; decide
    simp [this, Fits]
  split
  · rename_i h
    have : a.toInt = -1 := by rw [beq_iff_eq] at h; rw [h]; decide
    rw [this, bne_iff_ne, ne_eq, eq_toInt, lowest_toInt]
    unfold Fits at *; omega
  · rename_i hz hm
    have zero : a.toInt ≠ 0 := fun e => hz (by rw [beq_iff_eq, eq_toInt, e]; decide)
    have minus : a.toInt ≠ -1 := fun e => hm (by rw [beq_iff_eq, eq_toInt, e]; decide)
    rw [beq_iff_eq, eq_toInt, toInt_div minus]
    constructor
    · intro back
      -- The wrapped product is `a * b` and a remainder smaller than `a`, so nothing was cut off.
      have parts := Int.mul_tdiv_add_tmod (a * b).toInt a.toInt
      rw [back] at parts
      have small : ((a * b).toInt.tmod a.toInt).natAbs < a.toInt.natAbs := by
        rw [Int.natAbs_tmod]; exact Nat.mod_lt _ (by omega)
      have whole : ((2 ^ 64 : Nat) : Int) ∣ (a * b).toInt - a.toInt * b.toInt := by
        rw [Int64.toInt_mul]; exact Int.dvd_bmod_sub_self
      have same : (a * b).toInt - a.toInt * b.toInt = 0 := by
        obtain ⟨k, hk⟩ := whole
        unfold Fits at ha; omega
      have := fits (a * b)
      rwa [show a.toInt * b.toInt = (a * b).toInt by omega]
    · intro h
      rw [toInt_mul h, Int.mul_tdiv_cancel_left _ zero]

end Int64Facts
