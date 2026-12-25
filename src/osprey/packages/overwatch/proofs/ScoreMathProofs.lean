import score_math

/-!
  Code-linked Lean 4.25.0 proofs for `src/osprey/packages/overwatch/src/score_math.lean`
  ([OVERWATCH-MATH], [MATH-CODE]).

  This file directly `import`s `score_math` — the exact Lean source compiled into
  `overwatch::ScoreMath` by `osprey-math`. Zero hand-written copies of Osprey code,
  zero `sorry`, zero custom axioms.

  Scope: proves integer clamping invariants over Lean `Int64` for `clampAsideWidth`
  and `clampWindowLines`. The IEEE-754 `Float` functions in `score_math.lean`
  (`clamp01`, `combinedScore`, `pairScore`, `bandCode`, `shouldEarlyStop`,
  `scorePermille`) are checked separately by AST-extracted real-arithmetic Z3
  queries and bit-exact Lean-vs-Osprey differential execution in
  `proofs/verify_code_linked.py`. Nothing here proves properties of the surrounding
  `.ospml` engine, extractor, or index code.
-/

namespace overwatch.ScoreMathProofs

open overwatch.ScoreMath

private theorem int64_toInt_max (a b : Int64) :
    (max a b).toInt = max a.toInt b.toInt := by
  change (if a ≤ b then b else a).toInt = if a.toInt ≤ b.toInt then b.toInt else a.toInt
  split <;> rename_i h
  · rw [if_pos (Int64.le_iff_toInt_le.mp h)]
  · rw [if_neg (fun h' => h (Int64.le_iff_toInt_le.mpr h'))]

private theorem int64_toInt_min (a b : Int64) :
    (min a b).toInt = min a.toInt b.toInt := by
  change (if a ≤ b then a else b).toInt = if a.toInt ≤ b.toInt then a.toInt else b.toInt
  split <;> rename_i h
  · rw [if_pos (Int64.le_iff_toInt_le.mp h)]
  · rw [if_neg (fun h' => h (Int64.le_iff_toInt_le.mpr h'))]

-- ============================================================================
-- 1. `clampAsideWidth` (compiled directly into `overwatch::ScoreMath::clampAsideWidth`)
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

theorem clampAsideWidth_in_range (w : Int64)
    (hlo : (270 : Int) ≤ w.toInt) (hhi : w.toInt ≤ 460) :
    clampAsideWidth w = w := by
  unfold clampAsideWidth
  have h270 : (270 : Int64).toInt = 270 := by decide
  have h460 : (460 : Int64).toInt = 460 := by decide
  split
  · rename_i hlt; rw [Int64.lt_iff_toInt_lt, h270] at hlt; omega
  · split
    · rename_i hgt; simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, h460] at hgt; omega
    · rfl

theorem clampAsideWidth_idempotent (w : Int64) :
    clampAsideWidth (clampAsideWidth w) = clampAsideWidth w := by
  have ⟨hlo, hhi⟩ := clampAsideWidth_bounds w
  exact clampAsideWidth_in_range (clampAsideWidth w) hlo hhi

theorem clampAsideWidth_monotone (a b : Int64) (hab : a ≤ b) :
    clampAsideWidth a ≤ clampAsideWidth b := by
  rw [Int64.le_iff_toInt_le] at hab ⊢
  unfold clampAsideWidth
  have h270 : (270 : Int64).toInt = 270 := by decide
  have h460 : (460 : Int64).toInt = 460 := by decide
  by_cases ha1 : a < 270 <;> by_cases ha2 : a > 460 <;>
    by_cases hb1 : b < 270 <;> by_cases hb2 : b > 460
  all_goals simp only [ha1, ha2, hb1, hb2, ↓reduceIte]
  all_goals simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, h270, h460] at *
  all_goals omega

-- ============================================================================
-- 2. `clampWindowLines` (compiled directly into `overwatch::ScoreMath::clampWindowLines`)
-- ============================================================================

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

theorem clampWindowLines_in_range (span maxLines : Int64)
    (hlo : (4 : Int) ≤ span.toInt) (hhi : span.toInt ≤ max maxLines.toInt 4) :
    clampWindowLines span maxLines = span := by
  unfold clampWindowLines
  simp only []
  have h4 : (4 : Int64).toInt = 4 := by decide
  have hcap : (max maxLines 4).toInt = max maxLines.toInt 4 := by
    rw [int64_toInt_max, h4]
  split
  · rename_i hlt; rw [Int64.lt_iff_toInt_lt, h4] at hlt; omega
  · split
    · rename_i hgt; simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, hcap] at hgt; omega
    · rfl

theorem clampWindowLines_idempotent (span maxLines : Int64) :
    clampWindowLines (clampWindowLines span maxLines) maxLines =
      clampWindowLines span maxLines := by
  have ⟨hlo, hhi⟩ := clampWindowLines_bounds span maxLines
  exact clampWindowLines_in_range (clampWindowLines span maxLines) maxLines hlo hhi

theorem clampWindowLines_below_min (span maxLines : Int64) (hlt : span.toInt < 4) :
    clampWindowLines span maxLines = min (max maxLines 4) 12 := by
  unfold clampWindowLines
  simp only []
  have h4 : (4 : Int64).toInt = 4 := by decide
  have h : span < 4 := Int64.lt_iff_toInt_lt.mpr (by rw [h4]; exact hlt)
  simp [h]

theorem clampWindowLines_above_cap (span maxLines : Int64)
    (hgt : max maxLines.toInt 4 < span.toInt) :
    clampWindowLines span maxLines = max maxLines 4 := by
  unfold clampWindowLines
  simp only []
  have h4 : (4 : Int64).toInt = 4 := by decide
  have hcap : (max maxLines 4).toInt = max maxLines.toInt 4 := by
    rw [int64_toInt_max, h4]
  have hnotlt : ¬ (span < 4) := by
    rw [Int64.lt_iff_toInt_lt, h4]; omega
  have hgt' : span > max maxLines 4 := by
    simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, hcap]; exact hgt
  simp [hnotlt, hgt']

end overwatch.ScoreMathProofs
