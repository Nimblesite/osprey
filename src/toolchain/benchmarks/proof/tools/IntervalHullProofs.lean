/- A theorem here counts once MutantKit passes it and two agents who did not write it have signed it
   ([PROOF-GUARD-SIGNED]). A theorem that does not count yet says so in its own comment ([PROOF-GUARD-KIND]). -/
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
    need, and a value inside the bound is refused.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem hull_is_least (aLo aHi bLo bHi lo hi : Int64) :
    (lo.toInt ≤ (hullLow aLo bLo).toInt ∧ (hullHigh aHi bHi).toInt ≤ hi.toInt)
      ↔ (lo.toInt ≤ aLo.toInt ∧ aHi.toInt ≤ hi.toInt) ∧ (lo.toInt ≤ bLo.toInt ∧ bHi.toInt ≤ hi.toInt) := by
  unfold hullLow hullHigh
  rw [min_toInt, max_toInt]; omega

/-- If this is false: when two bounds hold for one value, `@osprey/bounded` keeps a range that leaves out a number the
    value can be, or one with a number that breaks one of the two bounds.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem both_iff (aLo aHi bLo bHi x : Int64) :
    Inside (upperLow aLo bLo) (lowerHigh aHi bHi) x ↔ Inside aLo aHi x ∧ Inside bLo bHi x := by
  unfold Inside upperLow lowerHigh
  rw [min_toInt, max_toInt]; omega

/-- Any number that meets both bounds makes the checker take them for a range and lies in that range, and every number of that
    range meets both. When it takes them for a range there is such a number, and the lower end is one. Otherwise it says
    that they contradict each other.
    If this is false: two bounds on one value that no number meets pass for a range, and `@osprey/bounded` misses the
    contradiction, or it finds one that isn't there and refuses correct code.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem an_overlap_has_a_number (aLo aHi bLo bHi x : Int64) :
    ((Inside aLo aHi x ∧ Inside bLo bHi x) ↔
      (overlaps aLo aHi bLo bHi = true ∧ Inside (upperLow aLo bLo) (lowerHigh aHi bHi) x)) ∧
    (overlaps aLo aHi bLo bHi = true ↔ Inside aLo aHi (upperLow aLo bLo) ∧ Inside bLo bHi (upperLow aLo bLo)) := by
  have ordered : overlaps aLo aHi bLo bHi = true ↔ (upperLow aLo bLo).toInt ≤ (lowerHigh aHi bHi).toInt := by
    unfold overlaps upperLow lowerHigh
    rw [decide_eq_true_iff, Int64.le_iff_toInt_le]
  have least : overlaps aLo aHi bLo bHi = true ↔ Inside aLo aHi (upperLow aLo bLo) ∧ Inside bLo bHi (upperLow aLo bLo) := by
    rw [ordered, ← both_iff]
    exact ⟨fun h => ⟨Int.le_refl _, h⟩, fun h => h.2⟩
  refine ⟨⟨fun both => ?_, fun it => (both_iff ..).1 it.2⟩, least⟩
  have inside := (both_iff ..).2 both
  exact ⟨ordered.2 (Int.le_trans inside.1 inside.2), inside⟩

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

/-- One shift keeps the order of two numbers. -/
private theorem shift_mono {x y : Int} (le : x ≤ y) (c : Int) : shiftedRight x c ≤ shiftedRight y c := by
  unfold shiftedRight
  split
  · exact Int.ediv_le_ediv (power_pos _) le
  · split <;> split <;> omega

/-- A shift moves a number toward 0, or toward -1 when it is negative, and never past it. -/
private theorem shift_toward (x c : Int) : min x 0 ≤ shiftedRight x c ∧ shiftedRight x c ≤ max x (-1) := by
  unfold shiftedRight
  split
  · have way := div_order (x := x) (m := 0) (n := c.toNat) (Nat.zero_le _)
    simp only [Int.pow_zero, Int.ediv_one] at way
    by_cases sign : x < 0
    · have := way.2 sign; have := Int.ediv_neg_of_neg_of_pos sign (power_pos c.toNat); omega
    · have := way.1 (by omega); have := Int.ediv_nonneg (a := x) (by omega) (Int.le_of_lt (power_pos c.toNat)); omega
  · split <;> omega

/-- Between two counts that a word has, a shift lies between those of the two. -/
private theorem shift_between (x : Int) {m n c : Int} (low : 0 ≤ m) (from_ : m ≤ c) (to : c ≤ n) (high : n < 64) :
    min (shiftedRight x m) (shiftedRight x n) ≤ shiftedRight x c ∧
      shiftedRight x c ≤ max (shiftedRight x m) (shiftedRight x n) := by
  unfold shiftedRight
  rw [if_pos (by omega), if_pos (by omega), if_pos (by omega)]
  have first := div_order (x := x) (m := m.toNat) (n := c.toNat) (by omega)
  have second := div_order (x := x) (m := c.toNat) (n := n.toNat) (by omega)
  by_cases sign : x < 0
  · have := first.2 sign; have := second.2 sign; omega
  · have := first.1 (by omega); have := second.1 (by omega); omega

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem shift_ends (aLo aHi cLo cHi : Int64) :
    ((shiftedLow aLo cLo cHi).toInt =
      if 0 ≤ cLo.toInt ∧ cLo.toInt ≤ cHi.toInt ∧ cHi.toInt < 64 then min (shiftedRight aLo.toInt cLo.toInt) (shiftedRight aLo.toInt cHi.toInt)
      else min aLo.toInt 0)
    ∧ ((shiftedHigh aHi cLo cHi).toInt =
      if 0 ≤ cLo.toInt ∧ cLo.toInt ≤ cHi.toInt ∧ cHi.toInt < 64 then max (shiftedRight aHi.toInt cLo.toInt) (shiftedRight aHi.toInt cHi.toInt)
      else max aHi.toInt (-1)) := by
  have countKnown_iff : countKnown cLo cHi = true ↔ 0 ≤ cLo.toInt ∧ cLo.toInt ≤ cHi.toInt ∧ cHi.toInt < 64 := by
    unfold countKnown
    simp only [Bool.and_eq_true, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, zero_toInt, most_toInt]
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
  · have nk : ¬ (0 ≤ cLo.toInt ∧ cLo.toInt ≤ cHi.toInt ∧ cHi.toInt < 64) := fun h => known (countKnown_iff.2 h)
    rw [if_neg nk, if_neg nk]
    unfold shiftedLow shiftedHigh
    rw [if_neg known, if_neg known, min_toInt, max_toInt, zero_toInt, minusOne_toInt]
    exact ⟨rfl, rfl⟩

/-- The range of `shiftRight (a, b)` holds every answer, and each of its ends is one where it can be. `max x aLo` is any
    number from `aLo` on, `min x aHi` any number up to `aHi`, and `count` any count from `cLo` to `cHi`, also one outside
    `[0, 63]`. When every count is one a word has, each end is an answer of `shiftRight`: the least or the greatest of what
    the two ends of the counts make of that end. Otherwise the range still reaches from the number to 0 or -1, where shifting stops.
    If this is false: `@osprey/bounded` leaves out an answer of `shiftRight` and accepts a value outside the bound you
    wrote, or the range is wider than its answers and an argument that keeps that bound is refused. -/
theorem shift_reached (aLo aHi cLo cHi x c : Int64) :
    let count := max cLo.toInt (min c.toInt cHi.toInt)
    ((shiftedLow aLo cLo cHi).toInt ≤ shiftedRight (max x.toInt aLo.toInt) count
      ∧ shiftedRight (min x.toInt aHi.toInt) count ≤ (shiftedHigh aHi cLo cHi).toInt)
    ∧ ((shiftedLow aLo cLo cHi).toInt =
      if 0 ≤ cLo.toInt ∧ cLo.toInt ≤ cHi.toInt ∧ cHi.toInt < 64 then min (shiftedRight aLo.toInt cLo.toInt) (shiftedRight aLo.toInt cHi.toInt)
      else min aLo.toInt 0)
    ∧ ((shiftedHigh aHi cLo cHi).toInt =
      if 0 ≤ cLo.toInt ∧ cLo.toInt ≤ cHi.toInt ∧ cHi.toInt < 64 then max (shiftedRight aHi.toInt cLo.toInt) (shiftedRight aHi.toInt cHi.toInt)
      else max aHi.toInt (-1)) := by
  intro count
  have ends := shift_ends aLo aHi cLo cHi
  refine ⟨?_, ends⟩
  rw [ends.1, ends.2]
  have low := shift_mono (show aLo.toInt ≤ max x.toInt aLo.toInt by omega) count
  have high := shift_mono (show min x.toInt aHi.toInt ≤ aHi.toInt by omega) count
  split
  · have lo := shift_between aLo.toInt (m := cLo.toInt) (n := cHi.toInt) (c := count) (by omega) (by omega) (by omega) (by omega)
    have hi := shift_between aHi.toInt (m := cLo.toInt) (n := cHi.toInt) (c := count) (by omega) (by omega) (by omega) (by omega)
    omega
  · have lo := shift_toward aLo.toInt count
    have hi := shift_toward aHi.toInt count
    omega

end bounded.IntervalHullProofs
