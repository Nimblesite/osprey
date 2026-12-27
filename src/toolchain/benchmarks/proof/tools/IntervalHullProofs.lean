/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import interval_hull
import Int64Facts

/-!
  What the rules of `src/osprey/packages/bounded/src/interval_hull.lean` answer, for every `int`
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE]). `osprey math` compiles that file into `bounded::IntervalHull`.
  Trusted: Lean, the generator, the Osprey compiler (`shiftedRight` below is what its `shiftRight` is specified to
  answer), and that the checker hands each rule the right ends (`packages/bounded/tests/rules.ospml` tests that).
-/

namespace bounded.IntervalHullProofs

open bounded.IntervalHull
open Int64Facts

/-- `x` lies in the interval from `lo` to `hi`. -/
def Inside (lo hi x : Int64) : Prop := lo.toInt ≤ x.toInt ∧ x.toInt ≤ hi.toInt

/-- What Osprey's `shiftRight` answers: `x` divided by two `count` times, rounded down. A count that no word has
    shifts every bit out and leaves the sign. -/
def shiftedRight (x count : Int) : Int :=
  if 0 ≤ count ∧ count < 64 then x / 2 ^ count.toNat else if x < 0 then -1 else 0

private theorem min_toInt (a b : Int64) : (min a b).toInt = min a.toInt b.toInt := by
  change (if a ≤ b then a else b).toInt = _
  split <;> rename_i h <;> rw [Int64.le_iff_toInt_le] at h <;> omega

private theorem max_toInt (a b : Int64) : (max a b).toInt = max a.toInt b.toInt := by
  change (if a ≤ b then b else a).toInt = _
  split <;> rename_i h <;> rw [Int64.le_iff_toInt_le] at h <;> omega

private theorem minusOne_toInt : (-1 : Int64).toInt = -1 := by decide
private theorem most_toInt : (63 : Int64).toInt = 63 := by decide

/-- If this is false: the range that `@osprey/bounded` gives a value coming from either branch of a `match` leaves out
    a number one branch returns, so a value outside the bound you wrote is accepted, or it is wider than both branches
    need, and a value inside the bound is refused. -/
theorem hull_is_least (aLo aHi bLo bHi lo hi : Int64) :
    (lo.toInt ≤ (hullLow aLo bLo).toInt ∧ (hullHigh aHi bHi).toInt ≤ hi.toInt)
      ↔ (lo.toInt ≤ aLo.toInt ∧ aHi.toInt ≤ hi.toInt) ∧ (lo.toInt ≤ bLo.toInt ∧ bHi.toInt ≤ hi.toInt) := by
  unfold hullLow hullHigh
  rw [min_toInt, max_toInt]; omega

/-- If this is false: when two bounds hold for one value, `@osprey/bounded` keeps a range that leaves out a number the
    value can be, or one with a number that breaks one of the two bounds. -/
theorem both_iff (aLo aHi bLo bHi x : Int64) :
    Inside (upperLow aLo bLo) (lowerHigh aHi bHi) x ↔ Inside aLo aHi x ∧ Inside bLo bHi x := by
  unfold Inside upperLow lowerHigh
  rw [min_toInt, max_toInt]; omega

/-- If this is false: `@osprey/bounded` says that two bounds on one value contradict each other although a number meets
    both, and refuses correct code.
    Given one: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the value: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given other: src/osprey/packages/bounded/src/intervals.ospml#at (the second range held for the same value) -/
theorem a_shared_number_overlaps {aLo aHi bLo bHi x : Int64} (one : Inside aLo aHi x) (other : Inside bLo bHi x) :
    overlaps aLo aHi bLo bHi = true := by
  have := (both_iff ..).2 ⟨one, other⟩
  have overlaps_ordered : overlaps aLo aHi bLo bHi = true ↔ (upperLow aLo bLo).toInt ≤ (lowerHigh aHi bHi).toInt := by
    unfold overlaps upperLow lowerHigh
    rw [decide_eq_true_iff, Int64.le_iff_toInt_le]
  rw [overlaps_ordered]
  unfold Inside at this; omega

/-- If this is false: two bounds on one value that no number meets pass for a range, and `@osprey/bounded` misses the
    contradiction. The number that meets both is the least one. -/
theorem an_overlap_has_a_number {aLo aHi bLo bHi : Int64} (yes : overlaps aLo aHi bLo bHi = true) :
    Inside aLo aHi (upperLow aLo bLo) ∧ Inside bLo bHi (upperLow aLo bLo) := by
  have overlaps_ordered : overlaps aLo aHi bLo bHi = true ↔ (upperLow aLo bLo).toInt ≤ (lowerHigh aHi bHi).toInt := by
    unfold overlaps upperLow lowerHigh
    rw [decide_eq_true_iff, Int64.le_iff_toInt_le]
  exact (both_iff ..).1 ⟨Int.le_refl _, overlaps_ordered.1 yes⟩

/-- If this is false: the range of `min (a, b)` leaves out an answer, and `@osprey/bounded` accepts an argument outside
    the bound you wrote.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand) -/
theorem least_range {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    Inside (hullLow aLo bLo) (lowerHigh aHi bHi) (min x y) := by
  unfold Inside hullLow lowerHigh at *
  rw [min_toInt, min_toInt, min_toInt]; omega

/-- If this is false: the range of `max (a, b)` leaves out an answer, and `@osprey/bounded` accepts an argument outside
    the bound you wrote.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand) -/
theorem greatest_range {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    Inside (upperLow aLo bLo) (hullHigh aHi bHi) (max x y) := by
  unfold Inside upperLow hullHigh at *
  rw [max_toInt, max_toInt, max_toInt]; omega

-- ============================================================================
-- shiftRight
-- ============================================================================

private theorem shift_toInt {x c : Int64} (low : 0 ≤ c.toInt) (high : c.toInt < 64) :
    (x >>> c).toInt = shiftedRight x.toInt c.toInt := by
  unfold shiftedRight
  rw [if_pos ⟨low, high⟩]
  have hc : (c.toBitVec.smod 64).toNat = c.toInt.toNat := by
    have h : (c.toBitVec.smod 64).toInt = c.toInt := by
      rw [BitVec.toInt_smod]
      change c.toInt.fmod 64 = c.toInt
      rw [Int.fmod_eq_emod_of_nonneg _ (by decide)]; omega
    have hn : ((c.toBitVec.smod 64).toNat : Int) = c.toInt := by
      have := BitVec.toInt_eq_toNat_cond (c.toBitVec.smod 64)
      have hb := (c.toBitVec.smod 64).isLt
      split at this <;> omega
    omega
  change ((x.toBitVec.sshiftRight' (c.toBitVec.smod 64))).toInt = _
  rw [BitVec.sshiftRight', BitVec.toInt_sshiftRight, hc, Int.shiftRight_eq_div_pow, Int.natCast_pow]
  rfl

private theorem power_le {m n : Nat} (h : m ≤ n) : (2 : Int) ^ m ≤ 2 ^ n := by
  exact_mod_cast Nat.pow_le_pow_right (by decide : 0 < 2) h

private theorem power_pos (n : Nat) : (0 : Int) < 2 ^ n := Int.pow_pos (by decide)

/-- A longer shift lowers a number that is not negative and raises one that is. -/
private theorem div_order {x : Int} {m n : Nat} (h : m ≤ n) :
    (0 ≤ x → x / 2 ^ n ≤ x / 2 ^ m) ∧ (x < 0 → x / 2 ^ m ≤ x / 2 ^ n) := by
  have pm := power_pos m; have pn := power_pos n; have le := power_le h
  constructor
  · intro hx
    have q := Int.ediv_nonneg hx (Int.le_of_lt pn)
    rw [Int.le_ediv_iff_mul_le pm]
    exact Int.le_trans (Int.mul_le_mul_of_nonneg_left le q) (Int.ediv_mul_le x (Int.ne_of_gt pn))
  · intro hx
    have q : x / 2 ^ m < 0 := Int.ediv_neg_of_neg_of_pos hx pm
    rw [Int.le_ediv_iff_mul_le pn]
    exact Int.le_trans (Int.mul_le_mul_of_nonpos_left (Int.le_of_lt q) le) (Int.ediv_mul_le x (Int.ne_of_gt pm))

/-- If this is false: the range of `shiftRight (a, b)` leaves out an answer, and `@osprey/bounded` accepts an argument
    outside the bound you wrote.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hc: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the shift count) -/
theorem shift_range {aLo aHi cLo cHi x c : Int64} (hx : Inside aLo aHi x) (hc : Inside cLo cHi c) :
    (shiftedLow aLo cLo cHi).toInt ≤ shiftedRight x.toInt c.toInt
      ∧ shiftedRight x.toInt c.toInt ≤ (shiftedHigh aHi cLo cHi).toInt := by
  have countKnown_iff : countKnown cLo cHi = true ↔ 0 ≤ cLo.toInt ∧ cHi.toInt < 64 := by
    unfold countKnown
    rw [Bool.and_eq_true, decide_eq_true_iff, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le,
      Int64.le_iff_toInt_le, zero_toInt, most_toInt]
    omega
  unfold Inside at hx hc
  by_cases known : countKnown cLo cHi = true
  · have k := countKnown_iff.1 known
    have ends_low : (shiftedLow aLo cLo cHi).toInt = shiftedRight aLo.toInt (if aLo.toInt < 0 then cLo else cHi).toInt := by
      unfold shiftedLow; rw [if_pos known]; simp only [Int64.lt_iff_toInt_lt, zero_toInt]; split <;> exact shift_toInt (by omega) (by omega)
    have ends_high : (shiftedHigh aHi cLo cHi).toInt = shiftedRight aHi.toInt (if aHi.toInt < 0 then cHi else cLo).toInt := by
      unfold shiftedHigh; rw [if_pos known]; simp only [Int64.lt_iff_toInt_lt, zero_toInt]; split <;> exact shift_toInt (by omega) (by omega)
    rw [ends_low, ends_high]
    unfold shiftedRight
    rw [if_pos (by omega : 0 ≤ c.toInt ∧ c.toInt < 64)]
    have p := power_pos c.toInt.toNat
    have low := Int.ediv_le_ediv p hx.1
    have high := Int.ediv_le_ediv p hx.2
    constructor
    · split <;> rename_i sign <;> rw [if_pos (by omega)]
      · exact Int.le_trans ((div_order (by omega)).2 sign) low
      · exact Int.le_trans ((div_order (by omega)).1 (by omega)) low
    · split <;> rename_i sign <;> rw [if_pos (by omega)]
      · exact Int.le_trans high ((div_order (by omega)).2 sign)
      · exact Int.le_trans high ((div_order (by omega)).1 (by omega))
  · unfold shiftedLow shiftedHigh
    rw [if_neg known, if_neg known, min_toInt, max_toInt, zero_toInt, minusOne_toInt]
    unfold shiftedRight
    split
    · have whole := div_order (x := x.toInt) (Nat.zero_le c.toInt.toNat)
      have p := power_pos c.toInt.toNat
      rw [Int.pow_zero, Int.ediv_one] at whole
      by_cases sign : x.toInt < 0
      · have := whole.2 sign
        have := Int.ediv_neg_of_neg_of_pos sign p
        omega
      · have := whole.1 (by omega)
        have := Int.ediv_nonneg (by omega : 0 ≤ x.toInt) (Int.le_of_lt p)
        omega
    · split <;> omega

/-- If this is false: the range of `shiftRight (a, b)` is wider than its answers when every count is one a word has, and
    `@osprey/bounded` refuses an argument that keeps the bound you wrote, or uses the wrong fallback when counts fall
    outside `[0, 63]`. Each end when counts are in `[0, 63]` is the exact min/max of the endpoint shifts.
    Given counts: src/osprey/packages/bounded/src/bounds.ospml#ranged (every range made from two ends passes it and it refuses a low end above the high end; the rest are bounds.ospml#literal, builtins.ospml#anyInt and builtins.ospml#join's hull of two such ranges) -/
theorem shift_reached {aLo aHi cLo cHi : Int64} (counts : cLo.toInt ≤ cHi.toInt) :
    ((shiftedLow aLo cLo cHi).toInt =
      if 0 ≤ cLo.toInt ∧ cHi.toInt < 64 then min (shiftedRight aLo.toInt cLo.toInt) (shiftedRight aLo.toInt cHi.toInt)
      else min aLo.toInt 0)
    ∧ ((shiftedHigh aHi cLo cHi).toInt =
      if 0 ≤ cLo.toInt ∧ cHi.toInt < 64 then max (shiftedRight aHi.toInt cLo.toInt) (shiftedRight aHi.toInt cHi.toInt)
      else max aHi.toInt (-1)) := by
  have countKnown_iff : countKnown cLo cHi = true ↔ 0 ≤ cLo.toInt ∧ cHi.toInt < 64 := by
    unfold countKnown
    rw [Bool.and_eq_true, decide_eq_true_iff, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le,
      Int64.le_iff_toInt_le, zero_toInt, most_toInt]
    omega
  by_cases known : countKnown cLo cHi = true
  · have k := countKnown_iff.1 known
    rw [if_pos k, if_pos k]
    have ord_lo := div_order (x := aLo.toInt) (m := cLo.toInt.toNat) (n := cHi.toInt.toNat) (by omega)
    have ord_hi := div_order (x := aHi.toInt) (m := cLo.toInt.toNat) (n := cHi.toInt.toNat) (by omega)
    constructor
    · unfold shiftedLow; rw [if_pos known]; simp only [Int64.lt_iff_toInt_lt, zero_toInt]
      split <;> rename_i sign
      · rw [shift_toInt (by omega) (by omega)]
        unfold shiftedRight
        rw [if_pos (by omega), if_pos (by omega)]
        have := ord_lo.2 sign; omega
      · rw [shift_toInt (by omega) (by omega)]
        unfold shiftedRight
        rw [if_pos (by omega), if_pos (by omega)]
        have := ord_lo.1 (by omega); omega
    · unfold shiftedHigh; rw [if_pos known]; simp only [Int64.lt_iff_toInt_lt, zero_toInt]
      split <;> rename_i sign
      · rw [shift_toInt (by omega) (by omega)]
        unfold shiftedRight
        rw [if_pos (by omega), if_pos (by omega)]
        have := ord_hi.2 sign; omega
      · rw [shift_toInt (by omega) (by omega)]
        unfold shiftedRight
        rw [if_pos (by omega), if_pos (by omega)]
        have := ord_hi.1 (by omega); omega
  · have nk : ¬ (0 ≤ cLo.toInt ∧ cHi.toInt < 64) := fun h => known (countKnown_iff.2 h)
    rw [if_neg nk, if_neg nk]
    unfold shiftedLow shiftedHigh
    rw [if_neg known, if_neg known, min_toInt, max_toInt, zero_toInt, minusOne_toInt]
    exact ⟨rfl, rfl⟩

end bounded.IntervalHullProofs
