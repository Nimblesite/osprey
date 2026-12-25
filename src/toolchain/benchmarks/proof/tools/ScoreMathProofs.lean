import score_math

/-!
  Theorems about `verdict`, `clampAsideWidth` and `clampWindowLines` in
  `src/osprey/packages/overwatch/src/score_math.lean` ([OVERWATCH-MATH], [MATH-CODE]).
  This file imports that source, the one `osprey math` compiles into
  `overwatch::ScoreMath`; `make _test_overwatch_proofs` checks it on every CI run.
  They say how `verdict` weighs the counts it is given. They do not say that the counts
  are right or that a flagged function is overfitted: tests and corpora measure that.
  Nothing here is about the `Float` functions.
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

-- ============================================================================
-- 3. `verdict` (compiled directly into `overwatch::ScoreMath::verdict`)
-- ============================================================================

section
variable (texts handedOver elsewhere asked tags oddest others : Int64)
  (canned respelled : Bool)

/-- The answer is always one of the four codes that `Evidence` knows. -/
theorem verdict_codes :
    verdict texts handedOver elsewhere asked tags oddest others canned respelled = 0 ∨
      verdict texts handedOver elsewhere asked tags oddest others canned respelled = 1 ∨
      verdict texts handedOver elsewhere asked tags oddest others canned respelled = 2 ∨
      verdict texts handedOver elsewhere asked tags oddest others canned respelled = 3 := by
  unfold verdict
  simp only []
  repeat' split
  all_goals simp

/-- A function that decides on no text that looks like data is never reported. -/
theorem verdict_needs_a_text (h : texts ≤ 0) :
    verdict texts handedOver elsewhere asked tags oddest others canned respelled = 0 := by
  simp [verdict, h]

/-- One text that no test hands over clears the function. -/
theorem verdict_needs_every_text (h : handedOver ≠ texts) :
    verdict texts handedOver elsewhere asked tags oddest others canned respelled = 0 := by
  simp [verdict, h]

/-- One text that code in another file holds too clears the function. -/
theorem verdict_clears_shared_texts (h : elsewhere ≠ 0) :
    verdict texts handedOver elsewhere asked tags oddest others canned respelled = 0 := by
  simp [verdict, h]

/-- A function that refuses every other text is never reported: its list may be complete. -/
theorem verdict_refusing_is_no_finding (h : others ≤ 0) :
    verdict texts handedOver elsewhere asked tags oddest others canned respelled ≠ 1 ∧
      verdict texts handedOver elsewhere asked tags oddest others canned respelled ≠ 2 := by
  have h2 : ¬ (others ≥ 2) := fun h' => absurd (Int64.le_trans h' h) (by decide)
  have h1 : ¬ (others ≥ 1) := fun h' => absurd (Int64.le_trans h' h) (by decide)
  unfold verdict
  simp only [h2, h1]
  repeat' split
  all_goals simp_all

/-- Nor is one that hands every other text back, such as a table of other names, unless
    its answers only spell its texts in another way. -/
theorem verdict_handing_back_is_no_finding (h : others ≤ 1) :
    verdict texts handedOver elsewhere asked tags oddest others canned false ≠ 1 ∧
      verdict texts handedOver elsewhere asked tags oddest others canned false ≠ 2 := by
  have h2 : ¬ (others ≥ 2) := fun h' => absurd (Int64.le_trans h' h) (by decide)
  unfold verdict
  simp only [h2]
  repeat' split
  all_goals simp_all

/-- What a function does with other texts only sorts what is listed into findings and
    what cannot be told. It never adds a function to the list or takes one off it. -/
theorem verdict_others_only_sorts (instead : Int64) :
    verdict texts handedOver elsewhere asked tags oddest others canned respelled = 0 ↔
      verdict texts handedOver elsewhere asked tags oddest instead canned respelled = 0 := by
  unfold verdict
  simp only []
  repeat' split
  all_goals simp

/-- Texts that read like ordinary words are not enough, unless the function only gives
    them back in another spelling. -/
theorem verdict_clears_plain_words (h : oddest ≤ 0) :
    verdict texts handedOver elsewhere asked tags oddest others canned false = 0 := by
  have h2 : ¬ (oddest ≥ 2) := fun h' => absurd (Int64.le_trans h' h) (by decide)
  have h1 : ¬ (oddest ≥ 1) := fun h' => absurd (Int64.le_trans h' h) (by decide)
  simp [verdict, h2, h1]

/-- Ordinary words alone never make a function suspect. -/
theorem verdict_plain_words_not_suspect (h : oddest ≤ 0) :
    verdict texts handedOver elsewhere asked tags oddest others canned respelled ≠ 2 := by
  have h2 : ¬ (oddest ≥ 2) := fun h' => absurd (Int64.le_trans h' h) (by decide)
  have h1 : ¬ (oddest ≥ 1) := fun h' => absurd (Int64.le_trans h' h) (by decide)
  unfold verdict
  simp only [h2, h1]
  repeat' split
  all_goals simp_all

/-- One text alone is never called suspect. -/
theorem verdict_suspect_needs_two
    (h : verdict texts handedOver elsewhere asked tags oddest others canned respelled = 2) :
    2 ≤ texts := by
  unfold verdict at h
  simp only [] at h
  repeat' split at h
  all_goals simp_all

/-- `Evidence.mayMatter` asks once with every text handed over and none held elsewhere.
    When that is nothing to report, no evidence changes it, so skipping it loses nothing. -/
theorem verdict_best_case
    (h : verdict texts texts 0 asked tags oddest others canned respelled = 0) :
    verdict texts handedOver elsewhere asked tags oddest others canned respelled = 0 := by
  by_cases hh : handedOver = texts
  · by_cases he : elsewhere = 0
    · rw [hh, he]; exact h
    · exact verdict_clears_shared_texts _ _ _ _ _ _ _ _ _ he
  · exact verdict_needs_every_text _ _ _ _ _ _ _ _ _ hh

end

end overwatch.ScoreMathProofs
