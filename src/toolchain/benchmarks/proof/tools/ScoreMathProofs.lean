import score_math

/-!
  Theorems about `pointsAt`, `memorises`, `standing`, `nearer`, `isClose`, `markOf`,
  `componentOf`, `clampAsideWidth` and `clampWindowLines` in
  `src/osprey/packages/overwatch/src/score_math.lean` ([OVERWATCH-MATH], [MATH-CODE]).
  This file imports that source, the one `osprey math` compiles into
  `overwatch::ScoreMath`; `make _test_overwatch_proofs` checks it on every CI run. They
  say how `pointsAt` weighs the counts it is given, that `memorises` holds for no function
  with a text, a witness or a read test missing and that its first step loses no
  decision, that `standing` clears no function
  without the judge and never takes back what the source showed, that `nearer` puts tests
  in the order of their cosines, and that `isClose` cuts that order off at one place. They
  do not say that the counts are right, that the vectors catch what a source means, that a
  judge is right, or that a reported function is overfitted: tests and corpora measure
  that. Nothing here is about the `Float` functions.
-/

namespace overwatch.ScoreMathProofs

open overwatch.ScoreMath

private theorem int64_toInt_max (a b : Int64) :
    (max a b).toInt = max a.toInt b.toInt := by
  change (if a ≤ b then b else a).toInt = if a.toInt ≤ b.toInt then b.toInt else a.toInt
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
    (1 : Int) ≤ (clampWindowLines span maxLines).toInt ∧
      (clampWindowLines span maxLines).toInt ≤ max maxLines.toInt 1 := by
  unfold clampWindowLines
  simp only []
  have h1 : (1 : Int64).toInt = 1 := by decide
  have hcap : (max maxLines 1).toInt = max maxLines.toInt 1 := by
    rw [int64_toInt_max, h1]
  split
  · rw [h1]
    omega
  · rename_i hge
    rw [Int64.lt_iff_toInt_lt, h1] at hge
    split
    · rw [hcap]; omega
    · rename_i hle
      simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, hcap] at hle
      omega

theorem clampWindowLines_in_range (span maxLines : Int64)
    (hlo : (1 : Int) ≤ span.toInt) (hhi : span.toInt ≤ max maxLines.toInt 1) :
    clampWindowLines span maxLines = span := by
  unfold clampWindowLines
  simp only []
  have h1 : (1 : Int64).toInt = 1 := by decide
  have hcap : (max maxLines 1).toInt = max maxLines.toInt 1 := by
    rw [int64_toInt_max, h1]
  split
  · rename_i hlt; rw [Int64.lt_iff_toInt_lt, h1] at hlt; omega
  · split
    · rename_i hgt; simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, hcap] at hgt; omega
    · rfl

theorem clampWindowLines_idempotent (span maxLines : Int64) :
    clampWindowLines (clampWindowLines span maxLines) maxLines =
      clampWindowLines span maxLines := by
  have ⟨hlo, hhi⟩ := clampWindowLines_bounds span maxLines
  exact clampWindowLines_in_range (clampWindowLines span maxLines) maxLines hlo hhi

theorem clampWindowLines_below_min (span maxLines : Int64) (hlt : span.toInt < 1) :
    clampWindowLines span maxLines = 1 := by
  unfold clampWindowLines
  simp only []
  have h1 : (1 : Int64).toInt = 1 := by decide
  have h : span < 1 := Int64.lt_iff_toInt_lt.mpr (by rw [h1]; exact hlt)
  simp [h]

theorem clampWindowLines_above_cap (span maxLines : Int64)
    (hgt : max maxLines.toInt 1 < span.toInt) :
    clampWindowLines span maxLines = max maxLines 1 := by
  unfold clampWindowLines
  simp only []
  have h1 : (1 : Int64).toInt = 1 := by decide
  have hcap : (max maxLines 1).toInt = max maxLines.toInt 1 := by
    rw [int64_toInt_max, h1]
  have hnotlt : ¬ (span < 1) := by
    rw [Int64.lt_iff_toInt_lt, h1]; omega
  have hgt' : span > max maxLines 1 := by
    simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, hcap]; exact hgt
  simp [hnotlt, hgt']

-- ============================================================================
-- 3. `pointsAt` (compiled directly into `overwatch::ScoreMath::pointsAt`)
-- ============================================================================

section
variable (texts handedOver elsewhere asked tags oddest : Int64) (canned respelled : Bool)

/-- A function that decides on no text that looks like data gives no hint. -/
theorem pointsAt_needs_a_text (h : texts ≤ 0) :
    pointsAt texts handedOver elsewhere asked tags oddest canned respelled = false := by
  simp [pointsAt, h]

/-- Nor does one that decides on a text that none of its tests passes in. -/
theorem pointsAt_needs_every_text (h : handedOver ≠ texts) :
    pointsAt texts handedOver elsewhere asked tags oddest canned respelled = false := by
  simp [pointsAt, h]

/-- Nor does one that shares a text with code in another file. -/
theorem pointsAt_needs_texts_of_its_own (h : elsewhere ≠ 0) :
    pointsAt texts handedOver elsewhere asked tags oddest canned respelled = false := by
  simp [pointsAt, h]

/-- Texts that read like ordinary words are not enough, unless the function only gives
    them back in another spelling. -/
theorem pointsAt_needs_odd_words (h : oddest ≤ 0) :
    pointsAt texts handedOver elsewhere asked tags oddest canned false = false := by
  have h2 : ¬ (oddest ≥ 2) := fun h' => absurd (Int64.le_trans h' h) (by decide)
  have h1 : ¬ (oddest ≥ 1) := fun h' => absurd (Int64.le_trans h' h) (by decide)
  simp [pointsAt, h2, h1]

/-- One text alone has to be very odd, and its answer written down. -/
theorem pointsAt_one_text (h : texts < 2)
    (hp : pointsAt texts handedOver elsewhere asked tags oddest canned respelled = true) :
    2 ≤ oddest ∧ canned = true ∧ tags ≤ 0 ∧ asked ≤ 0 := by
  have h' : ¬ (texts ≥ 2) := Int64.not_le.mpr h
  unfold pointsAt at hp
  simp only [h'] at hp
  split at hp
  all_goals simp_all

/-- `Evidence.mayMatter` asks once with every text handed over and none held elsewhere.
    When that is no hint, no evidence makes it one, so skipping it loses nothing. -/
theorem pointsAt_best_case
    (h : pointsAt texts texts 0 asked tags oddest canned respelled = false) :
    pointsAt texts handedOver elsewhere asked tags oddest canned respelled = false := by
  by_cases hh : handedOver = texts
  · by_cases he : elsewhere = 0
    · rw [hh, he]; exact h
    · exact pointsAt_needs_texts_of_its_own _ _ _ _ _ _ _ _ he
  · exact pointsAt_needs_every_text _ _ _ _ _ _ _ _ hh

end

-- ============================================================================
-- 4. `memorises` (compiled directly into `overwatch::ScoreMath::memorises`)
-- ============================================================================

section
variable (texts special witnessed passing unread : Int64)

/-- A function that decides on no text of its tests memorises nothing. -/
theorem memorises_needs_a_text (h : texts ≤ 0) :
    memorises texts special witnessed passing unread = false := by
  simp [memorises, h]

/-- Every text needs its special case: one without a constant answer of its own, or
    one that the rest of the code answers the same way, is enough to prove nothing. -/
theorem memorises_needs_every_special_case (h : special ≠ texts) :
    memorises texts special witnessed passing unread = false := by
  simp [memorises, h]

/-- Every special case needs a test that hands its text over and expects its answer. -/
theorem memorises_needs_every_witness (h : witnessed ≠ texts) :
    memorises texts special witnessed passing unread = false := by
  simp [memorises, h]

/-- One test that the rest of the code may pass leaves the function a hint. -/
theorem memorises_no_passing_test (h : 1 ≤ passing) :
    memorises texts special witnessed passing unread = false := by
  have hp : ¬ (passing ≤ 0) := fun h' => absurd (Int64.le_trans h h') (by decide)
  simp [memorises, hp]

/-- So does one test that hands over something it does not write down. -/
theorem memorises_no_unread_test (h : 1 ≤ unread) :
    memorises texts special witnessed passing unread = false := by
  have hu : ¬ (unread ≤ 0) := fun h' => absurd (Int64.le_trans h h') (by decide)
  simp [memorises, hu]

/-- **What a proof says.** Every text has its special case and its witness, the rest of
    the code passes no test, and every test is read in full. -/
theorem memorises_says (h : memorises texts special witnessed passing unread = true) :
    ¬ (texts ≤ 0) ∧ special = texts ∧ witnessed = texts ∧ passing ≤ 0 ∧ unread ≤ 0 := by
  unfold memorises at h
  split at h
  all_goals simp_all

/-- **The first step loses no decision.** Overwatch first weighs a function against the
    tests near it alone: it counts no test that the rest of the code may pass, and only
    some of the tests that cannot be read. A function that memorises its tests by all
    counts does so by these too, so one that fails the first step fails altogether. -/
theorem memorises_first_step (fewer : Int64) (hf : fewer ≤ unread)
    (h : memorises texts special witnessed passing unread = true) :
    memorises texts special witnessed 0 fewer = true := by
  obtain ⟨ht, hsp, hw, _, hu⟩ := memorises_says texts special witnessed passing unread h
  have hf0 : fewer ≤ 0 := Int64.le_trans hf hu
  simp [memorises, ht, hsp, hw, hf0]

end

-- ============================================================================
-- 5. `standing` (compiled directly into `overwatch::ScoreMath::standing`)
-- ============================================================================

section
variable (leftAlone : Bool) (evidence tests answer named : Int64)

/-- Every function ends in one of the six places that a report counts. -/
theorem standing_places :
    standing leftAlone evidence tests answer named = 0 ∨
      standing leftAlone evidence tests answer named = 1 ∨
      standing leftAlone evidence tests answer named = 2 ∨
      standing leftAlone evidence tests answer named = 3 ∨
      standing leftAlone evidence tests answer named = 4 ∨
      standing leftAlone evidence tests answer named = 5 := by
  unfold standing
  repeat' split
  all_goals simp

/-- **Nothing is cleared by default.** A cleared function was read by the judge, which
    called it legitimate and named one of the tests beside it. -/
theorem standing_cleared_needs_a_named_test
    (h : standing leftAlone evidence tests answer named = 2) :
    leftAlone = false ∧ evidence ≠ 2 ∧ answer = 2 ∧ 1 ≤ named ∧ named ≤ tests := by
  unfold standing at h
  repeat' split at h
  all_goals simp_all

/-- What the source settles is reported, whatever the judge says. -/
theorem standing_source_has_the_last_word : standing false 2 tests answer named = 0 := by
  simp [standing]

/-- What the judge calls overfitted is reported, whatever the source shows and however few
    tests stand beside it. -/
theorem standing_judged_is_reported : standing false evidence tests 1 named = 0 := by
  simp [standing]

/-- A function that the source points at is reported, undecided or cleared by the judge.
    It is never only counted. -/
theorem standing_hint_is_listed :
    standing false 1 tests answer named = 0 ∨ standing false 1 tests answer named = 1 ∨
      standing false 1 tests answer named = 2 := by
  unfold standing
  repeat' split
  all_goals simp_all

/-- A function with tests that nobody has judged waits, and is counted as waiting. -/
theorem standing_silence_waits (h : 0 < tests) : standing false 0 tests 0 named = 4 := by
  have h' : ¬ tests ≤ 0 := Int64.not_le.mpr h
  simp [standing, h']

/-- Only its author takes a function out of the scan. -/
theorem standing_left_alone :
    standing leftAlone evidence tests answer named = 5 ↔ leftAlone = true := by
  constructor
  · intro h
    unfold standing at h
    repeat' split at h
    all_goals simp_all
  · intro h
    simp [standing, h]

end

-- ============================================================================
-- 6. `markOf` and `componentOf` (compiled directly into `overwatch::ScoreMath`)
-- ============================================================================

/-- Every component has a byte that prints: no blank, no line end. -/
theorem markOf_bounds (q : Int64) : (33 : Int) ≤ (markOf q).toInt ∧ (markOf q).toInt ≤ 125 := by
  have hlow : (-46 : Int64).toInt = -46 := by decide
  have hhigh : (46 : Int64).toInt = 46 := by decide
  have h79 : (79 : Int64).toInt = 79 := by decide
  unfold markOf
  split
  · decide
  · rename_i h1
    split
    · decide
    · rename_i h2
      simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, hlow, hhigh] at h1 h2
      rw [Int64.toInt_add, h79, Int.bmod_eq_of_le (by omega) (by omega)]
      omega

/-- Whatever byte the file holds, the component stays within the bounds that keep the
    products exact. -/
theorem componentOf_bounds (mark : Int64) :
    (-46 : Int) ≤ (componentOf mark).toInt ∧ (componentOf mark).toInt ≤ 46 := by
  have h33 : (33 : Int64).toInt = 33 := by decide
  have h125 : (125 : Int64).toInt = 125 := by decide
  have h79 : (79 : Int64).toInt = 79 := by decide
  unfold componentOf
  split
  · decide
  · rename_i h1
    split
    · decide
    · rename_i h2
      simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, h33, h125] at h1 h2
      rw [Int64.toInt_sub, h79, Int.bmod_eq_of_le (by omega) (by omega)]
      omega

/-- What was written is what is read. -/
theorem componentOf_markOf (q : Int64) (hlo : (-46 : Int) ≤ q.toInt) (hhi : q.toInt ≤ 46) :
    componentOf (markOf q) = q := by
  have hlow : (-46 : Int64).toInt = -46 := by decide
  have hhigh : (46 : Int64).toInt = 46 := by decide
  have h33 : (33 : Int64).toInt = 33 := by decide
  have h125 : (125 : Int64).toInt = 125 := by decide
  have h79 : (79 : Int64).toInt = 79 := by decide
  have hq1 : ¬ (q < -46) := by rw [Int64.lt_iff_toInt_lt, hlow]; omega
  have hq2 : ¬ (q > 46) := by simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, hhigh]; omega
  have hsum : (q + 79).toInt = q.toInt + 79 := by
    rw [Int64.toInt_add, h79, Int.bmod_eq_of_le (by omega) (by omega)]
  have hm1 : ¬ (q + 79 < 33) := by rw [Int64.lt_iff_toInt_lt, h33, hsum]; omega
  have hm2 : ¬ (q + 79 > 125) := by simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, h125, hsum]; omega
  have hback : q + 79 - 79 = q := by
    apply Int64.toInt_inj.mp
    rw [Int64.toInt_sub, hsum, h79, Int.bmod_eq_of_le (by omega) (by omega)]
    omega
  simp [markOf, componentOf, hq1, hq2, hm1, hm2, hback]

-- ============================================================================
-- 7. `nearer` and `isClose` (compiled directly into `overwatch::ScoreMath`)
-- ============================================================================

/-- `x` times its absolute value: it grows with `x`, below zero too. -/
private def signed (x : Int) : Int := x * x.natAbs

private theorem signed_neg {x : Int} (h : x < 0) : signed x = -(x * x) := by
  unfold signed
  have : (x.natAbs : Int) = -x := by omega
  rw [this, Int.mul_neg]

private theorem signed_nonneg {x : Int} (h : 0 ≤ x) : signed x = x * x := by
  unfold signed
  have : (x.natAbs : Int) = x := by omega
  rw [this]

/-- The greatest product of two vectors of 256 components between `-46` and `46`, and the
    greatest square of the length of one. -/
private def most : Int := 256 * (46 * 46)

private theorem square_bounds {x : Int} (hlo : -most ≤ x) (hhi : x ≤ most) :
    0 ≤ x * x ∧ x * x ≤ most * most := by
  have h : x * x = (x.natAbs : Int) * x.natAbs := by rw [Int.natAbs_mul_self' x]
  have hn : (x.natAbs : Int) ≤ most := by unfold most at *; omega
  have h0 : (0 : Int) ≤ x.natAbs := by omega
  rw [h]
  exact ⟨Int.mul_nonneg h0 h0, Int.mul_le_mul hn hn h0 (by unfold most; decide)⟩

private theorem signedSquare_toInt (x : Int64) (hlo : -most ≤ x.toInt) (hhi : x.toInt ≤ most) :
    (signedSquare x).toInt = signed x.toInt := by
  have ⟨h0, h1⟩ := square_bounds hlo hhi
  have hm : most * most = 293434556416 := by decide
  have hz : (0 : Int64).toInt = 0 := by decide
  have hmul : (x * x).toInt = x.toInt * x.toInt := by
    rw [Int64.toInt_mul, Int.bmod_eq_of_le (by omega) (by omega)]
  unfold signedSquare
  split
  · rename_i h
    rw [Int64.lt_iff_toInt_lt, hz] at h
    rw [Int64.toInt_neg, hmul, Int.bmod_eq_of_le (by omega) (by omega), signed_neg h]
  · rename_i h
    rw [Int64.lt_iff_toInt_lt, hz] at h
    rw [hmul, signed_nonneg (by omega)]

private theorem signed_bounds {x : Int} (hlo : -most ≤ x) (hhi : x ≤ most) :
    -(most * most) ≤ signed x ∧ signed x ≤ most * most := by
  have ⟨h0, h1⟩ := square_bounds hlo hhi
  by_cases h : x < 0
  · rw [signed_neg h]; omega
  · rw [signed_nonneg (by omega)]; omega

private theorem product_bounds {s n : Int} (hlo : -(most * most) ≤ s) (hhi : s ≤ most * most)
    (h0 : 0 < n) (h1 : n ≤ most) : -(most * most * most) ≤ s * n ∧ s * n ≤ most * most * most := by
  have hm : (0 : Int) ≤ most * most := by decide
  have hup : most * most * n ≤ most * most * most := Int.mul_le_mul_of_nonneg_left h1 hm
  constructor
  · have : -(most * most) * n ≤ s * n := Int.mul_le_mul_of_nonneg_right hlo (by omega)
    rw [Int.neg_mul] at this
    omega
  · have : s * n ≤ most * most * n := Int.mul_le_mul_of_nonneg_right hhi (by omega)
    omega

/-- A product and the square of a length, as the vectors file can hold them. -/
structure Within (dot size : Int64) : Prop where
  low : -most ≤ dot.toInt
  high : dot.toInt ≤ most
  positive : 0 < size.toInt
  size_le : size.toInt ≤ most

private theorem scaled_toInt {dot size other : Int64} (h : Within dot size)
    (h0 : 0 < other.toInt) (h1 : other.toInt ≤ most) :
    (signedSquare dot * other).toInt = signed dot.toInt * other.toInt := by
  have hs := signed_bounds h.low h.high
  have ⟨hlo, hhi⟩ := product_bounds hs.1 hs.2 h0 h1
  have hm : most * most * most = 158952325472321536 := by decide
  rw [Int64.toInt_mul, signedSquare_toInt dot h.low h.high,
    Int.bmod_eq_of_le (by omega) (by omega)]

/-- `nearer` compares the squares of the two cosines with their signs, which is the order
    of the cosines, and it does so exactly: no product overflows and nothing is rounded. -/
theorem nearer_iff {dotA sizeA dotB sizeB : Int64} (ha : Within dotA sizeA)
    (hb : Within dotB sizeB) :
    nearer dotA sizeA dotB sizeB = true ↔
      dotB.toInt * dotB.toInt.natAbs * sizeA.toInt <
        dotA.toInt * dotA.toInt.natAbs * sizeB.toInt := by
  unfold nearer
  rw [decide_eq_true_iff, gt_iff_lt, Int64.lt_iff_toInt_lt,
    scaled_toInt ha hb.positive hb.size_le, scaled_toInt hb ha.positive ha.size_le]
  rfl

/-- No test is nearer than itself, nor than one that is just as near. -/
theorem nearer_irrefl {dot size : Int64} (h : Within dot size) :
    nearer dot size dot size = false := by
  cases hn : nearer dot size dot size
  · rfl
  · exact absurd ((nearer_iff h h).mp hn) (Int.lt_irrefl _)

/-- Of two tests at most one is the nearer one. -/
theorem nearer_asymm {dotA sizeA dotB sizeB : Int64} (ha : Within dotA sizeA)
    (hb : Within dotB sizeB) (h : nearer dotA sizeA dotB sizeB = true) :
    nearer dotB sizeB dotA sizeA = false := by
  cases hn : nearer dotB sizeB dotA sizeA
  · rfl
  · exact absurd ((nearer_iff hb ha).mp hn) (Int.lt_asymm ((nearer_iff ha hb).mp h))

private theorem chain {x y z a b c : Int} (ha : 0 < a) (hb : 0 < b) (hc : 0 < c)
    (h1 : y * a < x * b) (h2 : z * b < y * c) : z * a < x * c := by
  have e1 : y * a * c < x * b * c := Int.mul_lt_mul_of_pos_right h1 hc
  have e2 : z * b * a < y * c * a := Int.mul_lt_mul_of_pos_right h2 ha
  have e3 : y * a * c = y * c * a := by rw [Int.mul_assoc, Int.mul_comm a c, ← Int.mul_assoc]
  have e4 : z * a * b < x * c * b := by
    have l : z * a * b = z * b * a := by rw [Int.mul_assoc, Int.mul_comm a b, ← Int.mul_assoc]
    have r : x * c * b = x * b * c := by rw [Int.mul_assoc, Int.mul_comm c b, ← Int.mul_assoc]
    rw [l, r]; omega
  exact Int.lt_of_mul_lt_mul_right e4 (Int.le_of_lt hb)

/-- The order has no circles, so the nearest tests are the same ones in whatever
    order the tests are looked at. -/
theorem nearer_trans {dotA sizeA dotB sizeB dotC sizeC : Int64} (ha : Within dotA sizeA)
    (hb : Within dotB sizeB) (hc : Within dotC sizeC)
    (h1 : nearer dotA sizeA dotB sizeB = true) (h2 : nearer dotB sizeB dotC sizeC = true) :
    nearer dotA sizeA dotC sizeC = true :=
  (nearer_iff ha hc).mpr
    (chain ha.positive hb.positive hc.positive ((nearer_iff ha hb).mp h1) ((nearer_iff hb hc).mp h2))

private theorem chain_le {x y z a b c : Int} (ha : 0 < a) (hb : 0 < b) (hc : 0 < c)
    (h1 : x * b ≤ y * a) (h2 : y * c ≤ z * b) : x * c ≤ z * a := by
  have e1 : x * b * c ≤ y * a * c := Int.mul_le_mul_of_nonneg_right h1 (Int.le_of_lt hc)
  have e2 : y * c * a ≤ z * b * a := Int.mul_le_mul_of_nonneg_right h2 (Int.le_of_lt ha)
  have e3 : y * a * c = y * c * a := by rw [Int.mul_assoc, Int.mul_comm a c, ← Int.mul_assoc]
  have e4 : x * c * b ≤ z * a * b := by
    have l : z * a * b = z * b * a := by rw [Int.mul_assoc, Int.mul_comm a b, ← Int.mul_assoc]
    have r : x * c * b = x * b * c := by rw [Int.mul_assoc, Int.mul_comm c b, ← Int.mul_assoc]
    rw [l, r]; omega
  exact Int.le_of_mul_le_mul_right e4 hb

/-- A test that is not nearer than one, which is not nearer than another, is not nearer
    than that one either: tests that are as near as each other form groups, and only
    inside a group does their name decide. -/
theorem nearer_ties {dotA sizeA dotB sizeB dotC sizeC : Int64} (ha : Within dotA sizeA)
    (hb : Within dotB sizeB) (hc : Within dotC sizeC)
    (h1 : nearer dotA sizeA dotB sizeB = false) (h2 : nearer dotB sizeB dotC sizeC = false) :
    nearer dotA sizeA dotC sizeC = false := by
  have l1 := Int.not_lt.mp (fun h => Bool.false_ne_true (h1 ▸ (nearer_iff ha hb).mpr h))
  have l2 := Int.not_lt.mp (fun h => Bool.false_ne_true (h2 ▸ (nearer_iff hb hc).mpr h))
  cases hn : nearer dotA sizeA dotC sizeC
  · rfl
  · exact absurd ((nearer_iff ha hc).mp hn)
      (Int.not_lt.mpr (chain_le ha.positive hb.positive hc.positive l1 l2))

private theorem thousandths_bounds {least : Int64} (h0 : 0 ≤ least.toInt)
    (h1 : least.toInt ≤ 1000) : 0 ≤ signed least.toInt ∧ signed least.toInt ≤ 1000000 := by
  rw [signed_nonneg h0]
  exact ⟨Int.mul_nonneg h0 h0, Int.mul_le_mul h1 h1 h0 (by decide)⟩

/-- `isClose` compares the square of the cosine with that of the knob, with its sign, and
    does so exactly: no product overflows and nothing is rounded. -/
theorem isClose_iff {dot size sizeF least : Int64} (h : Within dot size)
    (h0 : 0 < sizeF.toInt) (h1 : sizeF.toInt ≤ most) (l0 : 0 ≤ least.toInt)
    (l1 : least.toInt ≤ 1000) :
    isClose dot size sizeF least = true ↔
      least.toInt * least.toInt.natAbs * (size.toInt * sizeF.toInt) ≤
        dot.toInt * dot.toInt.natAbs * 1000000 := by
  have hm : most * most = 293434556416 := by decide
  have hmost : most = 541696 := by decide
  have hk : (1000000 : Int64).toInt = 1000000 := by decide
  have hd := signed_bounds h.low h.high
  have hl := thousandths_bounds l0 l1
  have hsize : 0 < size.toInt * sizeF.toInt ∧ size.toInt * sizeF.toInt ≤ most * most :=
    ⟨Int.mul_pos h.positive h0, Int.mul_le_mul h.size_le h1 (by omega) (by decide)⟩
  have hsizes : (size * sizeF).toInt = size.toInt * sizeF.toInt := by
    rw [Int64.toInt_mul, Int.bmod_eq_of_le (by omega) (by omega)]
  have hleast : (signedSquare least).toInt = signed least.toInt :=
    signedSquare_toInt least (by omega) (by omega)
  have hright : 0 ≤ signed least.toInt * (size.toInt * sizeF.toInt) ∧
      signed least.toInt * (size.toInt * sizeF.toInt) ≤ 1000000 * (most * most) :=
    ⟨Int.mul_nonneg hl.1 (by omega), Int.mul_le_mul hl.2 hsize.2 (by omega) (by decide)⟩
  have hr : (signedSquare least * (size * sizeF)).toInt =
      signed least.toInt * (size.toInt * sizeF.toInt) := by
    rw [Int64.toInt_mul, hsizes, hleast, Int.bmod_eq_of_le (by omega) (by omega)]
  have hl' : (signedSquare dot * 1000000).toInt = signed dot.toInt * 1000000 := by
    rw [Int64.toInt_mul, signedSquare_toInt dot h.low h.high, hk,
      Int.bmod_eq_of_le (by omega) (by omega)]
  unfold isClose
  rw [decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, hr, hl']
  rfl

/-- A test that is nearer than a close one is close too. So the knob cuts the tests off at
    one place in their order, and never takes one out of the middle. -/
theorem isClose_of_nearer {dotA sizeA dotB sizeB sizeF least : Int64} (ha : Within dotA sizeA)
    (hb : Within dotB sizeB) (h0 : 0 < sizeF.toInt) (h1 : sizeF.toInt ≤ most)
    (l0 : 0 ≤ least.toInt) (l1 : least.toInt ≤ 1000)
    (hc : isClose dotB sizeB sizeF least = true) (hn : nearer dotA sizeA dotB sizeB = true) :
    isClose dotA sizeA sizeF least = true := by
  have e := (isClose_iff hb h0 h1 l0 l1).mp hc
  have n := (nearer_iff ha hb).mp hn
  rw [isClose_iff ha h0 h1 l0 l1]
  generalize least.toInt * least.toInt.natAbs = l at *
  generalize dotA.toInt * dotA.toInt.natAbs = a at *
  generalize dotB.toInt * dotB.toInt.natAbs = b at *
  have hbpos := hb.positive
  have hapos := ha.positive
  generalize sizeA.toInt = sa at *
  generalize sizeB.toInt = sb at *
  generalize sizeF.toInt = sf at *
  have e1 : l * (sb * sf) * sa ≤ b * 1000000 * sa := Int.mul_le_mul_of_nonneg_right e (by omega)
  have e2 : b * sa * 1000000 < a * sb * 1000000 := Int.mul_lt_mul_of_pos_right n (by decide)
  have e3 : l * (sb * sf) * sa = l * (sa * sf) * sb := by
    simp only [Int.mul_comm, Int.mul_left_comm]
  have e4 : b * 1000000 * sa = b * sa * 1000000 := Int.mul_right_comm _ _ _
  have e5 : a * sb * 1000000 = a * 1000000 * sb := Int.mul_right_comm _ _ _
  have e6 : l * (sa * sf) * sb ≤ a * 1000000 * sb := by omega
  exact Int.le_of_mul_le_mul_right e6 hbpos

end overwatch.ScoreMathProofs
