import kernel_rules
import score_math

/-!
  Theorems about the `[MATH-CODE]` leaf functions (`CodeLinkedProofs.lean`).

  This file imports the same `.lean` sources `osprey` compiles into the
  executed modules:
    - `kernel_rules`  (`proof.KernelRules`)  -> called by `overwatch::Salsa`
    - `score_math`    (`overwatch.ScoreMath`)-> called by `overwatch::Score`

  The functions are small (`a && b`, a comparison, a clamp), and so
  are the theorems: they say each function is the
  operation its name promises. They say nothing about the Osprey code that
  calls these functions. No `sorry`, no axioms beyond Lean's own.
-/

namespace KernelProofs.CodeLinked

open proof.KernelRules
open overwatch.ScoreMath

-- ============================================================================
-- Helper lemmas bridging Lean 4.25.0 `Int64` operations to mathematical `Int`
-- ============================================================================

/-- Bounded-range predicate ensuring `Int64` addition and subtraction never wrap. -/
def SafeInt64 (x : Int64) : Prop :=
  -(2 ^ 62 : Int) ≤ x.toInt ∧ x.toInt ≤ (2 ^ 62 - 1 : Int)

theorem int64_toInt_add_of_safe {a b : Int64} (ha : SafeInt64 a) (hb : SafeInt64 b) :
    (a + b).toInt = a.toInt + b.toInt := by
  have hlo : -((2 ^ 64 : Nat) : Int) ≤ (a.toInt + b.toInt) * 2 := by
    have := ha.1; have := hb.1; omega
  have hhi : (a.toInt + b.toInt) * 2 < ((2 ^ 64 : Nat) : Int) := by
    have := ha.2; have := hb.2; omega
  rw [Int64.toInt_add]
  exact Int.bmod_eq_of_le_mul_two hlo hhi

theorem int64_toInt_sub_of_safe {a b : Int64} (ha : SafeInt64 a) (hb : SafeInt64 b) :
    (a - b).toInt = a.toInt - b.toInt := by
  have hlo : -((2 ^ 64 : Nat) : Int) ≤ (a.toInt - b.toInt) * 2 := by
    have := ha.1; have := hb.2; omega
  have hhi : (a.toInt - b.toInt) * 2 < ((2 ^ 64 : Nat) : Int) := by
    have := ha.2; have := hb.1; omega
  rw [Int64.toInt_sub]
  exact Int.bmod_eq_of_le_mul_two hlo hhi

theorem int64_toInt_min (a b : Int64) : (min a b).toInt = min a.toInt b.toInt := by
  show (if a ≤ b then a else b).toInt = if a.toInt ≤ b.toInt then a.toInt else b.toInt
  simp only [Int64.le_iff_toInt_le]
  split <;> rfl

theorem int64_toInt_max (a b : Int64) : (max a b).toInt = max a.toInt b.toInt := by
  show (if a ≤ b then b else a).toInt = if a.toInt ≤ b.toInt then b.toInt else a.toInt
  simp only [Int64.le_iff_toInt_le]
  split <;> rfl

-- ============================================================================
-- 1. `proof.KernelRules` (Salsa red-green)
-- ============================================================================

theorem salsaDepFresh_refl (rev : Int64) :
    salsaDepFresh rev rev = true := by
  unfold salsaDepFresh
  simp [Int64.le_iff_toInt_le]

theorem salsaCellGreen_requires_fresh (hasCell sameDeps : Bool) :
    salsaCellGreen hasCell sameDeps false = false := by
  cases hasCell <;> cases sameDeps <;> rfl

theorem salsaNextChangedAt_early_cutoff (prevChanged curRev : Int64) :
    salsaNextChangedAt true prevChanged curRev = prevChanged := rfl

theorem salsaNextChangedAt_advances_on_diff (prevChanged curRev : Int64) :
    salsaNextChangedAt false prevChanged curRev = curRev := rfl

-- ============================================================================
-- 2. `overwatch.ScoreMath` (Actual Executed Int64 Clamping Functions!)
-- ============================================================================

theorem clampAsideWidth_bounds (w : Int64) :
    (270 : Int) ≤ (clampAsideWidth w).toInt ∧ (clampAsideWidth w).toInt ≤ 460 := by
  unfold clampAsideWidth
  have h270 : (270 : Int64).toInt = 270 := by decide
  have h460 : (460 : Int64).toInt = 460 := by decide
  split
  · rw [h270]; omega
  · rename_i h1
    rw [Int64.lt_iff_toInt_lt, h270] at h1
    split
    · rw [h460]; omega
    · rename_i h2
      simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, h460] at h2
      omega

theorem clampAsideWidth_idempotent (w : Int64) :
    clampAsideWidth (clampAsideWidth w) = clampAsideWidth w := by
  have hb := clampAsideWidth_bounds w
  have h270 : (270 : Int64).toInt = 270 := by decide
  have h460 : (460 : Int64).toInt = 460 := by decide
  generalize clampAsideWidth w = c at hb ⊢
  unfold clampAsideWidth
  split
  · rename_i hlt; rw [Int64.lt_iff_toInt_lt, h270] at hlt; omega
  · split
    · rename_i hgt; simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, h460] at hgt; omega
    · rfl

theorem clampWindowLines_bounds (span maxLines : Int64) :
    (4 : Int) ≤ (clampWindowLines span maxLines).toInt ∧
      (clampWindowLines span maxLines).toInt ≤ max maxLines.toInt 4 := by
  unfold clampWindowLines
  simp only []
  have h4 : (4 : Int64).toInt = 4 := by decide
  have h12 : (12 : Int64).toInt = 12 := by decide
  have hcap : (max maxLines 4).toInt = max maxLines.toInt 4 := by
    rw [int64_toInt_max, h4]
  split
  · rw [int64_toInt_min, hcap, h12]
    omega
  · rename_i h1
    rw [Int64.lt_iff_toInt_lt, h4] at h1
    split
    · rw [hcap]; omega
    · rename_i h2
      simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, hcap] at h2
      omega

end KernelProofs.CodeLinked
