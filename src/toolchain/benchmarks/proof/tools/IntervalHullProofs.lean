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
    need, and a value inside the bound is refused. -/
theorem hull_is_least (aLo aHi bLo bHi lo hi : Int64) :
    (lo.toInt ≤ (hullLow aLo bLo).toInt ∧ (hullHigh aHi bHi).toInt ≤ hi.toInt)
      ↔ (lo.toInt ≤ aLo.toInt ∧ aHi.toInt ≤ hi.toInt) ∧ (lo.toInt ≤ bLo.toInt ∧ bHi.toInt ≤ hi.toInt) := by
  unfold hullLow hullHigh
  rw [min_toInt, max_toInt]; omega

/-- The claim above leaves no other lower end. -/
private theorem hull_is_least_only_low (low : Int64 → Int64 → Int64)
    (claim : ∀ aLo aHi bLo bHi lo hi : Int64, (lo.toInt ≤ (low aLo bLo).toInt ∧ (hullHigh aHi bHi).toInt ≤ hi.toInt)
      ↔ (lo.toInt ≤ aLo.toInt ∧ aHi.toInt ≤ hi.toInt) ∧ (lo.toInt ≤ bLo.toInt ∧ bHi.toInt ≤ hi.toInt)) : low = hullLow := by
  funext aLo bLo
  have still : (hullHigh 0 0).toInt = (0 : Int64).toInt := by decide
  have one := claim aLo 0 bLo 0 (hullLow aLo bLo) 0; have two := claim aLo 0 bLo 0 (low aLo bLo) 0
  have three := hull_is_least aLo 0 bLo 0 (hullLow aLo bLo) 0; have four := hull_is_least aLo 0 bLo 0 (low aLo bLo) 0
  exact Int64.toInt_inj.mp (by omega)

/-- The claim above leaves no other upper end. -/
private theorem hull_is_least_only_high (high : Int64 → Int64 → Int64)
    (claim : ∀ aLo aHi bLo bHi lo hi : Int64, (lo.toInt ≤ (hullLow aLo bLo).toInt ∧ (high aHi bHi).toInt ≤ hi.toInt)
      ↔ (lo.toInt ≤ aLo.toInt ∧ aHi.toInt ≤ hi.toInt) ∧ (lo.toInt ≤ bLo.toInt ∧ bHi.toInt ≤ hi.toInt)) : high = hullHigh := by
  funext aHi bHi
  have still : (hullLow 0 0).toInt = (0 : Int64).toInt := by decide
  have one := claim 0 aHi 0 bHi 0 (hullHigh aHi bHi); have two := claim 0 aHi 0 bHi 0 (high aHi bHi)
  have three := hull_is_least 0 aHi 0 bHi 0 (hullHigh aHi bHi); have four := hull_is_least 0 aHi 0 bHi 0 (high aHi bHi)
  exact Int64.toInt_inj.mp (by omega)

/-- Two bounds that hold for one value: a number is from the lower end on exactly when it is from both lower ends on, and up to the upper
    end exactly when it is up to both upper ends, also where the two bounds have no number in common.
    If this is false: when two bounds hold for one value, `@osprey/bounded` keeps a range that leaves out a number the
    value can be, or one with a number that breaks one of the two bounds. -/
theorem both_iff (aLo aHi bLo bHi x : Int64) :
    ((upperLow aLo bLo).toInt ≤ x.toInt ↔ aLo.toInt ≤ x.toInt ∧ bLo.toInt ≤ x.toInt) ∧
    (x.toInt ≤ (lowerHigh aHi bHi).toInt ↔ x.toInt ≤ aHi.toInt ∧ x.toInt ≤ bHi.toInt) := by
  unfold upperLow lowerHigh
  rw [min_toInt, max_toInt]; omega

/-- The claim above leaves no other lower end: the end itself is from it on. -/
private theorem both_iff_only_low (low : Int64 → Int64 → Int64)
    (claim : ∀ aLo aHi bLo bHi x : Int64,
      ((low aLo bLo).toInt ≤ x.toInt ↔ aLo.toInt ≤ x.toInt ∧ bLo.toInt ≤ x.toInt) ∧
      (x.toInt ≤ (lowerHigh aHi bHi).toInt ↔ x.toInt ≤ aHi.toInt ∧ x.toInt ≤ bHi.toInt)) : low = upperLow := by
  funext aLo bLo
  have one := (claim aLo 0 bLo 0 (upperLow aLo bLo)).1; have two := (claim aLo 0 bLo 0 (low aLo bLo)).1
  have three := (both_iff aLo 0 bLo 0 (upperLow aLo bLo)).1; have four := (both_iff aLo 0 bLo 0 (low aLo bLo)).1
  exact Int64.toInt_inj.mp (by omega)

/-- The claim above leaves no other upper end. -/
private theorem both_iff_only_high (high : Int64 → Int64 → Int64)
    (claim : ∀ aLo aHi bLo bHi x : Int64,
      ((upperLow aLo bLo).toInt ≤ x.toInt ↔ aLo.toInt ≤ x.toInt ∧ bLo.toInt ≤ x.toInt) ∧
      (x.toInt ≤ (high aHi bHi).toInt ↔ x.toInt ≤ aHi.toInt ∧ x.toInt ≤ bHi.toInt)) : high = lowerHigh := by
  funext aHi bHi
  have one := (claim 0 aHi 0 bHi (lowerHigh aHi bHi)).2; have two := (claim 0 aHi 0 bHi (high aHi bHi)).2
  have three := (both_iff 0 aHi 0 bHi (lowerHigh aHi bHi)).2; have four := (both_iff 0 aHi 0 bHi (high aHi bHi)).2
  exact Int64.toInt_inj.mp (by omega)

/-- Any number that meets both bounds makes the checker take them for a range and lies in that range, and every number of that
    range meets both. When it takes them for a range there is such a number, and the lower end is one. Otherwise it says
    that they contradict each other.
    If this is false: two bounds on one value that no number meets pass for a range, and `@osprey/bounded` misses the
    contradiction, or it finds one that isn't there and refuses correct code. -/
theorem an_overlap_has_a_number (aLo aHi bLo bHi x : Int64) :
    ((Inside aLo aHi x ∧ Inside bLo bHi x) ↔
      (overlaps aLo aHi bLo bHi = true ∧ Inside (upperLow aLo bLo) (lowerHigh aHi bHi) x)) ∧
    (overlaps aLo aHi bLo bHi = true ↔ Inside aLo aHi (upperLow aLo bLo) ∧ Inside bLo bHi (upperLow aLo bLo)) := by
  have ordered : overlaps aLo aHi bLo bHi = true ↔ (upperLow aLo bLo).toInt ≤ (lowerHigh aHi bHi).toInt := by
    unfold overlaps upperLow lowerHigh
    rw [decide_eq_true_iff, Int64.le_iff_toInt_le]
  have least : overlaps aLo aHi bLo bHi = true ↔ Inside aLo aHi (upperLow aLo bLo) ∧ Inside bLo bHi (upperLow aLo bLo) := by
    have meet := both_iff aLo aHi bLo bHi (upperLow aLo bLo)
    unfold Inside
    rw [ordered]; omega
  have held := both_iff aLo aHi bLo bHi x
  refine ⟨?_, least⟩
  unfold Inside
  rw [ordered]; omega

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

/-- When every count is one a word has, each end is the least or the greatest of what the two ends of the counts make of the
    number it starts from. Otherwise the range reaches from that number to 0 or -1, where shifting stops.
    If this is false: `@osprey/bounded` gives `shiftRight` a range that ends too early and accepts a value outside the bound
    you wrote, or one that is wider than the answers and refuses an argument that keeps the bound. -/
theorem shift_ends (aLo aHi cLo cHi : Int64) :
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
