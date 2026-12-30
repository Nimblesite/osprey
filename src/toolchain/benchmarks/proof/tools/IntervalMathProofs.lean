/- A theorem here counts once MutantKit passes it and two agents who did not write it have signed it
   ([PROOF-GUARD-SIGNED]). A theorem that does not count yet says so in its own comment ([PROOF-GUARD-KIND]). -/
import interval_math
import Int64Facts

/-!
  What the interval rules of `@osprey/bounded` answer, for every `int` ([CORRECT-BY-CONSTRUCTION],
  [MATH-CODE]). This file imports `src/osprey/packages/bounded/src/interval_math.lean`, the one
  that `osprey math` compiles into `bounded::IntervalMath`, so a wrong rule there fails here.
  `make _test_interval_proofs` checks it on every CI run.

  Each range is sound (it holds every answer) and, where it says so, exact (both its ends are
  answers; for `*` an answer is the product held at the ends of `int`, see `product_exact`). The theorems on `intDiv`, `%`
  and `bitAnd` also say exactly when there is a range. The ends of `%` and `bitAnd` are the nearest that fit what they read
  (`remainder_exact`, `mask_exact`). Trusted: Lean, the generator with the meaning it gives each `Int64` operation
  (`make _test_math_oracle` compares the two), the Osprey compiler, and that the checker hands
  each rule the right ends (`src/osprey/packages/bounded/tests/rules.ospml` tests that).
-/

namespace bounded.IntervalMathProofs

open bounded.IntervalMath
open Int64Facts

/-- `n`, held at the ends of `int`: what `satAdd`, `satSub` and `satMul` answer. -/
def held (n : Int) : Int := max (-2 ^ 63) (min n (2 ^ 63 - 1))

/-- `x` lies in the interval from `lo` to `hi`. -/
def Inside (lo hi x : Int64) : Prop := lo.toInt ≤ x.toInt ∧ x.toInt ≤ hi.toInt

-- ============================================================================
-- Numbers
-- ============================================================================

private theorem min_toInt (a b : Int64) : (min a b).toInt = min a.toInt b.toInt := by
  change (if a ≤ b then a else b).toInt = _
  split <;> rename_i h <;> rw [Int64.le_iff_toInt_le] at h <;> omega

private theorem max_toInt (a b : Int64) : (max a b).toInt = max a.toInt b.toInt := by
  change (if a ≤ b then b else a).toInt = _
  split <;> rename_i h <;> rw [Int64.le_iff_toInt_le] at h <;> omega


-- ============================================================================
-- Sums, differences and products of two numbers
-- ============================================================================

/-- If this is false: `@osprey/bounded` takes a sum that overflows for one that fits, works out the end of its range
    with a wrapped number, and accepts an argument outside the bound you wrote.
    CONSTRUCTED, NOT YET PROVEN. -/
private theorem sumFits_iff (a b : Int64) : sumFits a b = true ↔ Fits (a.toInt + b.toInt) := sum_check a b

/-- If this is false: `@osprey/bounded` takes a difference that overflows for one that fits, works out the end of
    its range with a wrapped number, and accepts an argument outside the bound you wrote.
    CONSTRUCTED, NOT YET PROVEN. -/
private theorem differenceFits_iff (a b : Int64) : differenceFits a b = true ↔ Fits (a.toInt - b.toInt) :=
  difference_check a b

/-- If this is false: `@osprey/bounded` takes a product that overflows for one that fits, works out the end of its
    range with a wrapped number, and accepts an argument outside the bound you wrote.
    CONSTRUCTED, NOT YET PROVEN. -/
private theorem productFits_iff (a b : Int64) : productFits a b = true ↔ Fits (a.toInt * b.toInt) := product_check a b

/-- If this is false: an end of a range is a wrapped number and not the sum held at the ends of `int`, so a value is accepted as in range when it is not.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem cappedSum_held (a b : Int64) : (cappedSum a b).toInt = held (a.toInt + b.toInt) := by
  have ha := fits a; have hb := fits b
  have iff := sumFits_iff a b
  unfold cappedSum held
  split <;> rename_i h
  · have h := iff.1 h
    rw [toInt_add h]; unfold Fits at h; omega
  · have h := mt iff.2 h
    split <;> rename_i s <;> rw [Int64.lt_iff_toInt_lt, zero_toInt] at s <;>
      simp only [lowest_toInt, highest_toInt] <;> unfold Fits at * <;> omega

/-- If this is false: an end of a range is a wrapped number and not the difference held at the ends of `int`, so a value is accepted as in range when it is not.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem cappedDifference_held (a b : Int64) : (cappedDifference a b).toInt = held (a.toInt - b.toInt) := by
  have ha := fits a; have hb := fits b
  have iff := differenceFits_iff a b
  unfold cappedDifference held
  split <;> rename_i h
  · have h := iff.1 h
    rw [toInt_sub h]; unfold Fits at h; omega
  · have h := mt iff.2 h
    split <;> rename_i s <;> rw [Int64.lt_iff_toInt_lt, zero_toInt] at s <;>
      simp only [lowest_toInt, highest_toInt] <;> unfold Fits at * <;> omega

/-- If this is false: an end of a range is a wrapped number and not the product held at the ends of `int`, so a value is accepted as in range when it is not. -/
theorem cappedProduct_held (a b : Int64) : (cappedProduct a b).toInt = held (a.toInt * b.toInt) := by
  have iff := productFits_iff a b
  unfold cappedProduct held
  split <;> rename_i h
  · have h := iff.1 h
    rw [toInt_mul h]; unfold Fits at h; omega
  · have h := mt iff.2 h
    have sa := @Int64.lt_iff_toInt_lt a 0
    have sb := @Int64.lt_iff_toInt_lt b 0
    rw [zero_toInt] at sa sb
    split <;> rename_i s <;> simp only [beq_iff_eq, decide_eq_decide, sa, sb] at s <;>
      simp only [lowest_toInt, highest_toInt]
    · have : 0 ≤ a.toInt * b.toInt := by
        by_cases n : a.toInt < 0
        · exact Int.mul_nonneg_of_nonpos_of_nonpos (by omega) (by omega)
        · exact Int.mul_nonneg (by omega) (by omega)
      unfold Fits at h; omega
    · have : a.toInt * b.toInt ≤ 0 := by
        by_cases n : a.toInt < 0
        · exact Int.mul_nonpos_of_nonpos_of_nonneg (by omega) (by omega)
        · exact Int.mul_nonpos_of_nonneg_of_nonpos (by omega) (by omega)
      unfold Fits at h; omega

-- ============================================================================
-- The ranges of `+`, `-` and `*`, checked and held
-- ============================================================================

private theorem held_mono {m n : Int} (h : m ≤ n) : held m ≤ held n := by unfold held; omega

private theorem held_min (m n : Int) : held (min m n) = min (held m) (held n) := by unfold held; omega
private theorem held_max (m n : Int) : held (max m n) = max (held m) (held n) := by unfold held; omega

/-- [`satAdd`] Every held sum lies between the sums of the ends, which are sums themselves.
    If this is false: a sum can lie outside the range that `@osprey/bounded` works out for it, and an argument
    outside the bound you wrote is accepted.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem sum_range {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (cappedSum aLo bLo).toInt ≤ held (x.toInt + y.toInt) ∧ held (x.toInt + y.toInt) ≤ (cappedSum aHi bHi).toInt := by
  unfold Inside at *
  rw [cappedSum_held, cappedSum_held]
  exact ⟨held_mono (by omega), held_mono (by omega)⟩

/-- `+` has a range exactly when no sum overflows. When it has none, the two low ends or the two high ends are numbers whose
    sum overflows.
    If this is false: `+` is given a range although a sum can overflow, or is refused one although none can.
    Given ha: src/osprey/packages/bounded/src/bounds.ospml#ranged (every range made from two ends passes it and it refuses a low end above the high end; the rest are bounds.ospml#literal, builtins.ospml#anyInt and builtins.ospml#join's hull of two such ranges)
    Given hb: src/osprey/packages/bounded/src/bounds.ospml#ranged (the same, for the second range)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem sum_known {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    (sumKnown aLo aHi bLo bHi = true ↔ ∀ x y, Inside aLo aHi x → Inside bLo bHi y → Fits (x.toInt + y.toInt)) ∧
    (sumKnown aLo aHi bLo bHi = false ↔ ¬Fits (aLo.toInt + bLo.toInt) ∨ ¬Fits (aHi.toInt + bHi.toInt)) := by
  unfold sumKnown
  rw [← Bool.not_eq_true, Bool.and_eq_true, sumFits_iff, sumFits_iff]
  refine ⟨?_, by unfold Fits; omega⟩
  constructor
  · intro ⟨low, high⟩ x y hx hy
    unfold Inside Fits at *; omega
  · intro all
    exact ⟨all _ _ ⟨by omega, ha⟩ ⟨by omega, hb⟩, all _ _ ⟨ha, by omega⟩ ⟨hb, by omega⟩⟩

/-- [`satSub`] Every held difference lies between those of the opposite ends.
    If this is false: a difference can lie outside the range that `@osprey/bounded` works out for it, and an
    argument outside the bound you wrote is accepted.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem difference_range {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (cappedDifference aLo bHi).toInt ≤ held (x.toInt - y.toInt)
      ∧ held (x.toInt - y.toInt) ≤ (cappedDifference aHi bLo).toInt := by
  unfold Inside at *
  rw [cappedDifference_held, cappedDifference_held]
  exact ⟨held_mono (by omega), held_mono (by omega)⟩

/-- `-` has a range exactly when no difference overflows. When it has none, a low end and the other side's high end are
    numbers whose difference overflows.
    If this is false: `-` is given a range although a difference can overflow, or is refused one although none can.
    Given ha: src/osprey/packages/bounded/src/bounds.ospml#ranged (every range made from two ends passes it and it refuses a low end above the high end; the rest are bounds.ospml#literal, builtins.ospml#anyInt and builtins.ospml#join's hull of two such ranges)
    Given hb: src/osprey/packages/bounded/src/bounds.ospml#ranged (the same, for the second range)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem difference_known {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    (differenceKnown aLo aHi bLo bHi = true ↔
      ∀ x y, Inside aLo aHi x → Inside bLo bHi y → Fits (x.toInt - y.toInt)) ∧
    (differenceKnown aLo aHi bLo bHi = false ↔ ¬Fits (aLo.toInt - bHi.toInt) ∨ ¬Fits (aHi.toInt - bLo.toInt)) := by
  unfold differenceKnown
  rw [← Bool.not_eq_true, Bool.and_eq_true, differenceFits_iff, differenceFits_iff]
  refine ⟨?_, by unfold Fits; omega⟩
  constructor
  · intro ⟨low, high⟩ x y hx hy
    unfold Inside Fits at *; omega
  · intro all
    exact ⟨all _ _ ⟨by omega, ha⟩ ⟨hb, by omega⟩, all _ _ ⟨ha, by omega⟩ ⟨by omega, hb⟩⟩

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem least_toInt (a b c d : Int64) :
    (least a b c d).toInt = min (min a.toInt b.toInt) (min c.toInt d.toInt) := by
  unfold least; simp only [min_toInt]

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem greatest_toInt (a b c d : Int64) :
    (greatest a b c d).toInt = max (max a.toInt b.toInt) (max c.toInt d.toInt) := by
  unfold greatest; simp only [max_toInt]

/-- A line is highest and lowest at its ends. -/
private theorem along {c l t h : Int} (lo : l ≤ t) (hi : t ≤ h) :
    (c * l ≤ c * t ∧ c * t ≤ c * h) ∨ (c * h ≤ c * t ∧ c * t ≤ c * l) := by
  by_cases s : 0 ≤ c
  · exact .inl ⟨Int.mul_le_mul_of_nonneg_left lo s, Int.mul_le_mul_of_nonneg_left hi s⟩
  · exact .inr ⟨Int.mul_le_mul_of_nonpos_left (by omega) hi, Int.mul_le_mul_of_nonpos_left (by omega) lo⟩

/-- Every product of two intervals lies between the products of their ends. -/
private theorem corners {al ah bl bh x y : Int} (x1 : al ≤ x) (x2 : x ≤ ah) (y1 : bl ≤ y) (y2 : y ≤ bh) :
    min (min (al * bl) (al * bh)) (min (ah * bl) (ah * bh)) ≤ x * y
      ∧ x * y ≤ max (max (al * bl) (al * bh)) (max (ah * bl) (ah * bh)) := by
  have across := along (c := y) x1 x2
  have low := along (c := al) y1 y2
  have high := along (c := ah) y1 y2
  rw [Int.mul_comm y al, Int.mul_comm y x, Int.mul_comm y ah] at across
  omega

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem product_inside {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (productLow aLo aHi bLo bHi).toInt ≤ held (x.toInt * y.toInt)
      ∧ held (x.toInt * y.toInt) ≤ (productHigh aLo aHi bLo bHi).toInt := by
  have := corners hx.1 hx.2 hy.1 hy.2
  unfold productLow productHigh
  rw [least_toInt, greatest_toInt]
  simp only [cappedProduct_held, ← held_min, ← held_max]
  exact ⟨held_mono this.1, held_mono this.2⟩

/-- The least and the greatest of four numbers are two of the four. -/
private theorem among {P : Int → Prop} {p q r s : Int} (hp : P p) (hq : P q) (hr : P r) (hs : P s) :
    P (min (min p q) (min r s)) ∧ P (max (max p q) (max r s)) := by
  constructor
  · rcases (by omega : min (min p q) (min r s) = p ∨ min (min p q) (min r s) = q
      ∨ min (min p q) (min r s) = r ∨ min (min p q) (min r s) = s) with h | h | h | h <;> rw [h] <;> assumption
  · rcases (by omega : max (max p q) (max r s) = p ∨ max (max p q) (max r s) = q
      ∨ max (max p q) (max r s) = r ∨ max (max p q) (max r s) = s) with h | h | h | h <;> rw [h] <;> assumption

-- WEAK: stays true when `greatest` just hands back `a`, or when `least` just hands back `a`.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem product_ends {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    (Inside aLo aHi aLo ∧ Inside aLo aHi aHi ∧ Inside bLo bHi bLo ∧ Inside bLo bHi bHi)
      ∧ ((productLow aLo aHi bLo bHi).toInt = held (aLo.toInt * bLo.toInt)
        ∨ (productLow aLo aHi bLo bHi).toInt = held (aLo.toInt * bHi.toInt)
        ∨ (productLow aLo aHi bLo bHi).toInt = held (aHi.toInt * bLo.toInt)
        ∨ (productLow aLo aHi bLo bHi).toInt = held (aHi.toInt * bHi.toInt))
      ∧ ((productHigh aLo aHi bLo bHi).toInt = held (aLo.toInt * bLo.toInt)
        ∨ (productHigh aLo aHi bLo bHi).toInt = held (aLo.toInt * bHi.toInt)
        ∨ (productHigh aLo aHi bLo bHi).toInt = held (aHi.toInt * bLo.toInt)
        ∨ (productHigh aLo aHi bLo bHi).toInt = held (aHi.toInt * bHi.toInt)) := by
  refine ⟨⟨⟨by omega, ha⟩, ⟨ha, by omega⟩, ⟨by omega, hb⟩, ⟨hb, by omega⟩⟩, ?_⟩
  unfold productLow productHigh
  rw [least_toInt, greatest_toInt]
  exact among
    (P := fun n => n = held (aLo.toInt * bLo.toInt) ∨ n = held (aLo.toInt * bHi.toInt)
      ∨ n = held (aHi.toInt * bLo.toInt) ∨ n = held (aHi.toInt * bHi.toInt))
    (.inl (cappedProduct_held _ _)) (.inr (.inl (cappedProduct_held _ _)))
    (.inr (.inr (.inl (cappedProduct_held _ _)))) (.inr (.inr (.inr (cappedProduct_held _ _))))

/-- [`satMul`] Every held product lies in the range, and both ends of the range are held products of two numbers of the
    intervals: `held (x * y)`, the product held at the ends of `int`, which is the product itself only when that fits. The two
    numbers are named: an end of the first interval and an end of the second.
    If this is false: a product can lie outside the range that `@osprey/bounded` works out for it, and an argument outside the
    bound you wrote is accepted; or that range is wider than any product reaches, and a valid program is refused for a value it
    can never have.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem product_exact {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    ((productLow aLo aHi bLo bHi).toInt ≤ held (x.toInt * y.toInt)
      ∧ held (x.toInt * y.toInt) ≤ (productHigh aLo aHi bLo bHi).toInt) ∧
    (Inside aLo aHi aLo ∧ Inside aLo aHi aHi ∧ Inside bLo bHi bLo ∧ Inside bLo bHi bHi)
      ∧ ((productLow aLo aHi bLo bHi).toInt = held (aLo.toInt * bLo.toInt)
        ∨ (productLow aLo aHi bLo bHi).toInt = held (aLo.toInt * bHi.toInt)
        ∨ (productLow aLo aHi bLo bHi).toInt = held (aHi.toInt * bLo.toInt)
        ∨ (productLow aLo aHi bLo bHi).toInt = held (aHi.toInt * bHi.toInt))
      ∧ ((productHigh aLo aHi bLo bHi).toInt = held (aLo.toInt * bLo.toInt)
        ∨ (productHigh aLo aHi bLo bHi).toInt = held (aLo.toInt * bHi.toInt)
        ∨ (productHigh aLo aHi bLo bHi).toInt = held (aHi.toInt * bLo.toInt)
        ∨ (productHigh aLo aHi bLo bHi).toInt = held (aHi.toInt * bHi.toInt)) :=
  ⟨product_inside hx hy, product_ends (Int.le_trans hx.1 hx.2) (Int.le_trans hy.1 hy.2)⟩

/-- `*` has a range exactly when no product overflows. When it has none, an end of each side are numbers whose product
    overflows.
    If this is false: `*` is given a range although a product can overflow, or is refused one although none can.
    Given ha: src/osprey/packages/bounded/src/bounds.ospml#ranged (every range made from two ends passes it and it refuses a low end above the high end; the rest are bounds.ospml#literal, builtins.ospml#anyInt and builtins.ospml#join's hull of two such ranges)
    Given hb: src/osprey/packages/bounded/src/bounds.ospml#ranged (the same, for the second range)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem product_known {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    (productKnown aLo aHi bLo bHi = true ↔ ∀ x y, Inside aLo aHi x → Inside bLo bHi y → Fits (x.toInt * y.toInt)) ∧
    (productKnown aLo aHi bLo bHi = false ↔ ¬Fits (aLo.toInt * bLo.toInt) ∨ ¬Fits (aLo.toInt * bHi.toInt) ∨
      ¬Fits (aHi.toInt * bLo.toInt) ∨ ¬Fits (aHi.toInt * bHi.toInt)) := by
  unfold productKnown
  rw [← Bool.not_eq_true]
  simp only [Bool.and_eq_true, productFits_iff]
  refine ⟨?_, by unfold Fits; omega⟩
  constructor
  · intro ⟨⟨⟨p, q⟩, r⟩, s⟩ x y hx hy
    have := corners hx.1 hx.2 hy.1 hy.2
    unfold Fits at *; omega
  · intro all
    have a1 : Inside aLo aHi aLo := ⟨by omega, ha⟩
    have a2 : Inside aLo aHi aHi := ⟨ha, by omega⟩
    have b1 : Inside bLo bHi bLo := ⟨by omega, hb⟩
    have b2 : Inside bLo bHi bHi := ⟨hb, by omega⟩
    exact ⟨⟨⟨all _ _ a1 b1, all _ _ a1 b2⟩, all _ _ a2 b1⟩, all _ _ a2 b2⟩

-- ============================================================================
-- `covers`
-- ============================================================================

/-- One interval covers another exactly when it holds each of its numbers. When it does not, one of the other's ends lies
    outside it.
    If this is false: a value is accepted where a narrower range is required although some of its numbers lie outside it.
    Given hb: src/osprey/packages/bounded/src/bounds.ospml#ranged (every range made from two ends passes it and it refuses a low end above the high end; the rest are bounds.ospml#literal, builtins.ospml#anyInt and builtins.ospml#join's hull of two such ranges)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem covers_iff {aLo aHi bLo bHi : Int64} (hb : bLo.toInt ≤ bHi.toInt) :
    (covers aLo aHi bLo bHi = true ↔ ∀ x, Inside bLo bHi x → Inside aLo aHi x) ∧
    (covers aLo aHi bLo bHi = false ↔ ¬Inside aLo aHi bLo ∨ ¬Inside aLo aHi bHi) := by
  unfold covers Inside
  rw [← Bool.not_eq_true, Bool.and_eq_true, decide_eq_true_iff, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le,
    Int64.le_iff_toInt_le]
  refine ⟨?_, by omega⟩
  constructor
  · intro h x hx; omega
  · intro all
    have low := all bLo ⟨by omega, hb⟩
    have high := all bHi ⟨hb, by omega⟩
    omega

-- ============================================================================
-- `intDiv`, `%` and `bitAnd`
-- ============================================================================

private theorem tdiv_down {n d e : Int} (hn : 0 ≤ n) (hd : 0 < d) (h : d ≤ e) : n.tdiv e ≤ n.tdiv d := by
  rw [Int.tdiv_eq_ediv_of_nonneg hn, Int.tdiv_eq_ediv_of_nonneg hn]
  apply Int.le_ediv_of_mul_le hd
  have := Int.ediv_mul_le n (b := e) (by omega)
  have := Int.mul_le_mul_of_nonneg_left h (Int.ediv_nonneg hn (by omega : (0 : Int) ≤ e))
  omega

private theorem tdiv_up {n d e : Int} (hn : n ≤ 0) (hd : 0 < d) (h : d ≤ e) : n.tdiv d ≤ n.tdiv e := by
  have := tdiv_down (n := -n) (by omega) hd h
  rw [Int.neg_tdiv, Int.neg_tdiv] at this
  omega

/-- Between the quotients by the two ends of the divisor. -/
private theorem tdiv_between {n l d h : Int} (hl : 1 ≤ l) (h1 : l ≤ d) (h2 : d ≤ h) :
    min (n.tdiv l) (n.tdiv h) ≤ n.tdiv d ∧ n.tdiv d ≤ max (n.tdiv l) (n.tdiv h) := by
  by_cases s : 0 ≤ n
  · have := tdiv_down s (by omega) h1; have := tdiv_down s (by omega) h2; omega
  · have := tdiv_up (n := n) (by omega) (by omega) h1; have := tdiv_up (n := n) (by omega) (by omega) h2; omega

private theorem minus_one_toInt : (-1 : Int64).toInt = -1 := by decide

/-- The same for divisors below zero: both signs turned around, so the order of the dividends turns too. -/
private theorem tdiv_between_below {n l d h : Int} (hh : h ≤ -1) (h1 : l ≤ d) (h2 : d ≤ h) :
    min (n.tdiv l) (n.tdiv h) ≤ n.tdiv d ∧ n.tdiv d ≤ max (n.tdiv l) (n.tdiv h) := by
  have turned := tdiv_between (n := -n) (l := -h) (d := -d) (h := -l) (by omega) (by omega) (by omega)
  simp only [Int.neg_tdiv_neg] at turned
  omega

private theorem tdiv_falls {a b c : Int} (hc : c ≤ -1) (h : a ≤ b) : b.tdiv c ≤ a.tdiv c := by
  have := Int.tdiv_le_tdiv (a := -b) (b := -a) (c := -c) (by omega) (by omega)
  rwa [Int.neg_tdiv_neg, Int.neg_tdiv_neg] at this

private theorem divided_toInt {a b : Int64} (h : a.toInt ≠ -2 ^ 63 ∨ b.toInt ≠ -1) : (a / b).toInt = a.toInt.tdiv b.toInt := by
  by_cases one : b.toInt = -1
  · have := fits a
    rw [Int64.toInt_div, one, Int.tdiv_neg, Int.tdiv_one]
    exact bmod_fits (by unfold Fits at *; omega)
  · exact toInt_div one

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem quotientKnown_iff (aLo bLo bHi : Int64) :
    quotientKnown aLo bLo bHi = true ↔ bLo.toInt ≤ bHi.toInt ∧
      (1 ≤ bLo.toInt ∨ (bHi.toInt ≤ -1 ∧ (aLo.toInt ≠ -2 ^ 63 ∨ bHi.toInt ≠ -1))) := by
  unfold quotientKnown
  simp only [Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_iff, bne_iff_ne, ne_eq, ge_iff_le, Int64.le_iff_toInt_le,
    eq_toInt, one_toInt, minus_one_toInt, lowest_toInt]

-- WEAK: stays true when `quotientKnown` always answers false.
/-- The two ends as quotients of the ends of the two intervals.
    CONSTRUCTED, NOT YET PROVEN. -/
private theorem quotient_values {aLo aHi bLo bHi : Int64} (known : quotientKnown aLo bLo bHi = true)
    (ha : aLo.toInt ≤ aHi.toInt) :
    (1 ≤ bLo.toInt ∧ bLo.toInt ≤ bHi.toInt ∧
      (quotientLow aLo aHi bLo bHi).toInt = min (aLo.toInt.tdiv bLo.toInt) (aLo.toInt.tdiv bHi.toInt) ∧
      (quotientHigh aLo aHi bLo bHi).toInt = max (aHi.toInt.tdiv bLo.toInt) (aHi.toInt.tdiv bHi.toInt)) ∨
    (bHi.toInt ≤ -1 ∧ bLo.toInt ≤ bHi.toInt ∧
      (quotientLow aLo aHi bLo bHi).toInt = min (aHi.toInt.tdiv bLo.toInt) (aHi.toInt.tdiv bHi.toInt) ∧
      (quotientHigh aLo aHi bLo bHi).toInt = max (aLo.toInt.tdiv bLo.toInt) (aLo.toInt.tdiv bHi.toInt)) := by
  have ⟨order, sign⟩ := (quotientKnown_iff aLo bLo bHi).1 known
  have low := fits aLo
  unfold Fits at low
  unfold quotientLow quotientHigh
  simp only [ge_iff_le, Int64.le_iff_toInt_le, one_toInt]
  rcases sign with above | ⟨below, room⟩
  · left
    rw [if_pos above, if_pos above, min_toInt, max_toInt, divided_toInt (by omega), divided_toInt (by omega),
      divided_toInt (by omega), divided_toInt (by omega)]
    exact ⟨above, order, rfl, rfl⟩
  · right
    rw [if_neg (by omega), if_neg (by omega), min_toInt, max_toInt, divided_toInt (by omega), divided_toInt (by omega),
      divided_toInt (by omega), divided_toInt (by omega)]
    exact ⟨below, order, rfl, rfl⟩

-- WEAK: stays true when `quotientKnown` always answers false.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem quotient_inside {aLo aHi bLo bHi x y : Int64} (known : quotientKnown aLo bLo bHi = true)
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (quotientLow aLo aHi bLo bHi).toInt ≤ x.toInt.tdiv y.toInt ∧
      x.toInt.tdiv y.toInt ≤ (quotientHigh aLo aHi bLo bHi).toInt := by
  unfold Inside at *
  rcases quotient_values known (Int.le_trans hx.1 hx.2) with ⟨sign, _, low, high⟩ | ⟨sign, _, low, high⟩ <;> rw [low, high]
  · have := tdiv_between (n := aLo.toInt) sign hy.1 hy.2
    have := tdiv_between (n := aHi.toInt) sign hy.1 hy.2
    have := Int.tdiv_le_tdiv (c := y.toInt) (by omega) hx.1
    have := Int.tdiv_le_tdiv (c := y.toInt) (by omega) hx.2
    omega
  · have := tdiv_between_below (n := aLo.toInt) sign hy.1 hy.2
    have := tdiv_between_below (n := aHi.toInt) sign hy.1 hy.2
    have := tdiv_falls (c := y.toInt) (by omega) hx.1
    have := tdiv_falls (c := y.toInt) (by omega) hx.2
    omega

-- WEAK: stays true when `quotientKnown` always answers false.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem quotient_ends {aLo aHi bLo bHi : Int64} (known : quotientKnown aLo bLo bHi = true)
    (ha : aLo.toInt ≤ aHi.toInt) :
    ((quotientLow aLo aHi bLo bHi).toInt = aLo.toInt.tdiv bLo.toInt ∨
        (quotientLow aLo aHi bLo bHi).toInt = aLo.toInt.tdiv bHi.toInt ∨
        (quotientLow aLo aHi bLo bHi).toInt = aHi.toInt.tdiv bLo.toInt ∨
        (quotientLow aLo aHi bLo bHi).toInt = aHi.toInt.tdiv bHi.toInt) ∧
      ((quotientHigh aLo aHi bLo bHi).toInt = aLo.toInt.tdiv bLo.toInt ∨
        (quotientHigh aLo aHi bLo bHi).toInt = aLo.toInt.tdiv bHi.toInt ∨
        (quotientHigh aLo aHi bLo bHi).toInt = aHi.toInt.tdiv bLo.toInt ∨
        (quotientHigh aLo aHi bLo bHi).toInt = aHi.toInt.tdiv bHi.toInt) := by
  rcases quotient_values known ha with ⟨_, _, low, high⟩ | ⟨_, _, low, high⟩ <;> rw [low, high] <;> omega

/-- `intDiv` has a range exactly when every division of the two intervals has an answer: zero is not among the divisors, and
    the least `int` is not divided by -1, the one quotient that overflows. Whenever that is so, every quotient lies in the
    range, and each of its two ends is itself a quotient: of an end of the first interval by an end of the second.
    If this is false: an `intDiv` can lie outside the range that `@osprey/bounded` works out for it, and an argument outside
    the bound you wrote is accepted; or it gets no range, or one wider than any quotient reaches, and a valid program is refused.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand)
    Given claim: src/osprey/packages/bounded/src/builtins.ospml#intDivBound (it hands the two ends over only with the answer of `quotientKnown`, which says no exactly in the two cases that stand in front; without it bounds.ospml#ranged makes no range)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem quotient_exact {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (quotientKnown aLo bLo bHi = true ↔
      ¬Inside bLo bHi 0 ∧ (¬Inside aLo aHi (-9223372036854775808) ∨ ¬Inside bLo bHi (-1))) ∧
    (Inside bLo bHi 0 ∨ (Inside aLo aHi (-9223372036854775808) ∧ Inside bLo bHi (-1)) ∨
      (((quotientLow aLo aHi bLo bHi).toInt ≤ x.toInt.tdiv y.toInt ∧
          x.toInt.tdiv y.toInt ≤ (quotientHigh aLo aHi bLo bHi).toInt) ∧
        (Inside aLo aHi aLo ∧ Inside aLo aHi aHi ∧ Inside bLo bHi bLo ∧ Inside bLo bHi bHi) ∧
        ((quotientLow aLo aHi bLo bHi).toInt = aLo.toInt.tdiv bLo.toInt ∨
          (quotientLow aLo aHi bLo bHi).toInt = aLo.toInt.tdiv bHi.toInt ∨
          (quotientLow aLo aHi bLo bHi).toInt = aHi.toInt.tdiv bLo.toInt ∨
          (quotientLow aLo aHi bLo bHi).toInt = aHi.toInt.tdiv bHi.toInt) ∧
        ((quotientHigh aLo aHi bLo bHi).toInt = aLo.toInt.tdiv bLo.toInt ∨
          (quotientHigh aLo aHi bLo bHi).toInt = aLo.toInt.tdiv bHi.toInt ∨
          (quotientHigh aLo aHi bLo bHi).toInt = aHi.toInt.tdiv bLo.toInt ∨
          (quotientHigh aLo aHi bLo bHi).toInt = aHi.toInt.tdiv bHi.toInt))) := by
  have held : quotientKnown aLo bLo bHi = true ↔
      ¬Inside bLo bHi 0 ∧ (¬Inside aLo aHi (-9223372036854775808) ∨ ¬Inside bLo bHi (-1)) := by
    have := fits aLo
    rw [quotientKnown_iff]
    unfold Inside Fits at *
    rw [zero_toInt, minus_one_toInt, lowest_toInt]
    omega
  have ends (known : quotientKnown aLo bLo bHi = true) :=
    And.intro (quotient_inside known hx hy) (And.intro (show Inside aLo aHi aLo ∧ Inside aLo aHi aHi ∧ Inside bLo bHi bLo ∧
      Inside bLo bHi bHi by unfold Inside at *; omega) (quotient_ends known (Int.le_trans hx.1 hx.2)))
  refine ⟨held, ?_⟩
  by_cases zero : Inside bLo bHi 0
  · exact .inl zero
  by_cases dividend : Inside aLo aHi (-9223372036854775808)
  · by_cases divisor : Inside bLo bHi (-1)
    · exact .inr (.inl ⟨dividend, divisor⟩)
    · exact .inr (.inr (ends (held.2 ⟨zero, .inr divisor⟩)))
  · exact .inr (.inr (ends (held.2 ⟨zero, .inl dividend⟩)))

/-- A remainder has the sign of the dividend, is no farther from zero than it, and nearer to zero than the divisor. -/
private theorem tmod_bounds (x : Int) {y : Int} (hy : y ≠ 0) :
    min x 0 ≤ x.tmod y ∧ x.tmod y ≤ max x 0 ∧ (x.tmod y).natAbs < y.natAbs := by
  have size : (x.tmod y).natAbs = x.natAbs % y.natAbs := Int.natAbs_tmod ..
  have small := Nat.mod_le x.natAbs y.natAbs
  have less := Nat.mod_lt x.natAbs (show 0 < y.natAbs by omega)
  by_cases sign : 0 ≤ x
  · have := Int.tmod_nonneg y sign; omega
  · have turned := Int.tmod_nonneg y (show 0 ≤ -x by omega)
    rw [Int.neg_tmod] at turned; omega

-- WEAK: it only repeats the code.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem remainderKnown_iff (bLo bHi : Int64) :
    remainderKnown bLo bHi = true ↔ bLo.toInt ≤ bHi.toInt ∧ (1 ≤ bLo.toInt ∨ bHi.toInt ≤ -1) := by
  unfold remainderKnown
  simp only [Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, one_toInt, minus_one_toInt]

/-- The divisor that is farthest from zero, of an interval without zero. -/
def farthest (bLo bHi : Int64) : Int64 := if 0 < bLo.toInt then bHi else bLo

/-- A dividend that leaves the end `low` when it is divided by `far`: that end itself or, when every dividend is above zero,
    a multiple of `far`. -/
def dividendLow (aLo low far : Int) : Int := if aLo ≤ 0 then low else aLo * far.natAbs

/-- The same for the end `high`: itself or, when every dividend is below zero, a multiple of `far`. -/
def dividendHigh (aHi high far : Int) : Int := if 0 ≤ aHi then high else aHi * far.natAbs

/-- The two ends as numbers.
    CONSTRUCTED, NOT YET PROVEN. -/
private theorem remainder_values (aLo aHi : Int64) {bLo bHi : Int64} (known : remainderKnown bLo bHi = true) :
    let far := farthest bLo bHi
    Inside bLo bHi far ∧ (∀ y, Inside bLo bHi y → y.toInt ≠ 0 ∧ y.toInt.natAbs ≤ far.toInt.natAbs) ∧
      (remainderLow aLo bLo bHi).toInt = min 0 (max aLo.toInt (1 - far.toInt.natAbs)) ∧
      (remainderHigh aHi bLo bHi).toInt = max 0 (min aHi.toInt (far.toInt.natAbs - 1)) := by
  have ⟨order, sign⟩ := (remainderKnown_iff bLo bHi).1 known
  have first := fits bLo
  have last := fits bHi
  unfold Fits at first last
  have reach : (remainderReach bLo bHi).toInt = if 1 ≤ bLo.toInt then bHi.toInt - 1 else -1 - bLo.toInt := by
    unfold remainderReach
    simp only [ge_iff_le, Int64.le_iff_toInt_le, one_toInt]
    split
    · rw [toInt_sub (by rw [one_toInt]; unfold Fits; omega), one_toInt]
    · rw [toInt_sub (by rw [minus_one_toInt]; unfold Fits; omega), minus_one_toInt]
  have low (far : Int) (is : (remainderReach bLo bHi).toInt = far.natAbs - 1) (some' : far ≠ 0) :
      (remainderLow aLo bLo bHi).toInt = min 0 (max aLo.toInt (1 - far.natAbs)) := by
    have room := fits (remainderReach bLo bHi)
    unfold Fits at room
    unfold remainderLow
    simp only [ge_iff_le, Int64.le_iff_toInt_le, zero_toInt]
    split
    · rw [zero_toInt]; omega
    · rw [max_toInt, toInt_sub (by rw [zero_toInt]; unfold Fits; omega), zero_toInt]; omega
  have high (far : Int) (is : (remainderReach bLo bHi).toInt = far.natAbs - 1) (some' : far ≠ 0) :
      (remainderHigh aHi bLo bHi).toInt = max 0 (min aHi.toInt (far.natAbs - 1)) := by
    unfold remainderHigh
    simp only [Int64.le_iff_toInt_le, zero_toInt]
    split
    · rw [zero_toInt]; omega
    · rw [min_toInt]; omega
  dsimp only
  unfold Inside farthest
  rcases sign with above | below
  · have is : (remainderReach bLo bHi).toInt = bHi.toInt.natAbs - 1 := by rw [reach, if_pos above]; omega
    rw [if_pos (by omega)]
    exact ⟨by omega, fun y hy => by omega, low _ is (by omega), high _ is (by omega)⟩
  · have is : (remainderReach bLo bHi).toInt = bLo.toInt.natAbs - 1 := by rw [reach, if_neg (by omega)]; omega
    rw [if_neg (by omega)]
    exact ⟨by omega, fun y hy => by omega, low _ is (by omega), high _ is (by omega)⟩

-- WEAK: stays true when `remainderKnown` always answers false.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem remainder_inside {aLo aHi bLo bHi x y : Int64} (known : remainderKnown bLo bHi = true)
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (remainderLow aLo bLo bHi).toInt ≤ x.toInt.tmod y.toInt ∧ x.toInt.tmod y.toInt ≤ (remainderHigh aHi bLo bHi).toInt := by
  have ⟨_, near, low, high⟩ := remainder_values aLo aHi known
  have ⟨nonzero, less⟩ := near y hy
  have := tmod_bounds x.toInt nonzero
  unfold Inside at hx
  omega

-- WEAK: stays true when `remainderKnown` always answers false.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem remainder_ends (aLo aHi : Int64) {bLo bHi : Int64} (known : remainderKnown bLo bHi = true) :
    let far := farthest bLo bHi
    let least := dividendLow aLo.toInt (remainderLow aLo bLo bHi).toInt far.toInt
    let most := dividendHigh aHi.toInt (remainderHigh aHi bLo bHi).toInt far.toInt
    Inside bLo bHi far ∧ (aLo.toInt ≤ least ∧ (remainderLow aLo bLo bHi).toInt = least.tmod far.toInt) ∧
      most ≤ aHi.toInt ∧ (remainderHigh aHi bLo bHi).toInt = most.tmod far.toInt := by
  have ⟨member, near, low, high⟩ := remainder_values aLo aHi known
  dsimp only at *
  generalize farthest bLo bHi = far at *
  have ⟨nonzero, _⟩ := near far member
  have itself (n : Int) (less : n.natAbs < far.toInt.natAbs) : n.tmod far.toInt = n := by
    have size : (n.tmod far.toInt).natAbs = n.natAbs % far.toInt.natAbs := Int.natAbs_tmod ..
    rw [Nat.mod_eq_of_lt less] at size
    have := tmod_bounds n nonzero
    omega
  have multiple (n : Int) : (n * far.toInt.natAbs).tmod far.toInt = 0 :=
    Int.tmod_eq_zero_of_dvd (Int.dvd_trans Int.dvd_natAbs_self (Int.dvd_mul_left ..))
  have wide : (1 : Int) ≤ far.toInt.natAbs := by omega
  refine ⟨member, ?_, ?_⟩
  · unfold dividendLow
    split
    · exact ⟨by omega, (itself _ (by omega)).symm⟩
    · have := Int.mul_le_mul_of_nonneg_left wide (show 0 ≤ aLo.toInt by omega)
      exact ⟨by omega, by rw [multiple, low]; omega⟩
  · unfold dividendHigh
    split
    · exact ⟨by omega, (itself _ (by omega)).symm⟩
    · have := Int.mul_le_mul_of_nonpos_left (a := aHi.toInt) (show aHi.toInt ≤ 0 by omega) wide
      exact ⟨by omega, by rw [multiple, high]; omega⟩

/-- `%` has a range exactly when zero is not among the divisors. Whenever that is so, every remainder lies in it, whatever the
    signs, and neither end can be nearer, given what it reads. The low end reads the least dividend: a number from there up
    leaves exactly that remainder. The high end reads the greatest dividend, and a number from there down leaves exactly that.
    Both are named, `dividendLow` and `dividendHigh`, and so is the divisor, `farthest`. (The dividends of a short interval can
    leave a shorter range.)
    If this is false: a `%` can lie outside the range that `@osprey/bounded` works out for it, and an argument outside the
    bound you wrote is accepted; or it gets no range, or one that no such remainder fills, and a valid program is refused.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand)
    Given claim: src/osprey/packages/bounded/src/builtins.ospml#remBound (it hands the two ends over only with the answer of `remainderKnown`, which says no exactly when zero is a divisor; without it bounds.ospml#ranged makes no range)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem remainder_exact {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (remainderKnown bLo bHi = true ↔ ¬Inside bLo bHi 0) ∧
    let far := farthest bLo bHi
    let least := dividendLow aLo.toInt (remainderLow aLo bLo bHi).toInt far.toInt
    let most := dividendHigh aHi.toInt (remainderHigh aHi bLo bHi).toInt far.toInt
    (Inside bLo bHi 0 ∨
      (((remainderLow aLo bLo bHi).toInt ≤ x.toInt.tmod y.toInt ∧
          x.toInt.tmod y.toInt ≤ (remainderHigh aHi bLo bHi).toInt) ∧
        Inside bLo bHi far ∧ (aLo.toInt ≤ least ∧ (remainderLow aLo bLo bHi).toInt = least.tmod far.toInt) ∧
        most ≤ aHi.toInt ∧ (remainderHigh aHi bLo bHi).toInt = most.tmod far.toInt)) := by
  have held : remainderKnown bLo bHi = true ↔ ¬Inside bLo bHi 0 := by
    rw [remainderKnown_iff]
    unfold Inside at *
    rw [zero_toInt]
    omega
  refine ⟨held, ?_⟩
  by_cases zero : Inside bLo bHi 0
  · exact .inl zero
  · exact .inr ⟨remainder_inside (held.2 zero) hx hy, remainder_ends aLo aHi (held.2 zero)⟩

/-- A number that is not negative keeps only some of its bits under `bitAnd`. -/
private theorem and_below {x : Int64} (y : Int64) (h : 0 ≤ x.toInt) : 0 ≤ (x &&& y).toInt ∧ (x &&& y).toInt ≤ x.toInt := by
  have small := BitVec.toInt_eq_toNat_cond x.toBitVec
  have kept : (x.toBitVec &&& y.toBitVec).toNat ≤ x.toBitVec.toNat := by
    rw [BitVec.toNat_and]; exact Nat.and_le_left
  have both := BitVec.toInt_eq_toNat_cond (x.toBitVec &&& y.toBitVec)
  have := x.toBitVec.isLt
  change 0 ≤ x.toBitVec.toInt at h
  change 0 ≤ (x.toBitVec &&& y.toBitVec).toInt ∧ (x.toBitVec &&& y.toBitVec).toInt ≤ x.toBitVec.toInt
  split at small <;> split at both <;> omega

private theorem and_comm (x y : Int64) : x &&& y = y &&& x := by
  apply Int64.toBitVec_inj.1
  exact BitVec.and_comm x.toBitVec y.toBitVec

-- WEAK: stays true when `maskKnown` always answers false.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem mask_inside {aLo aHi bLo bHi x y : Int64} (known : maskKnown aLo bLo = true)
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    0 ≤ (x &&& y).toInt ∧ (x &&& y).toInt ≤ (maskHigh aLo aHi bLo bHi).toInt := by
  have left := and_below (x := x) y
  have right := and_below (x := y) x
  rw [and_comm y x] at right
  unfold Inside at *
  unfold maskKnown at known
  unfold maskHigh
  simp only [Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, zero_toInt] at *
  split
  · rw [min_toInt]; omega
  split <;> omega

/-- Two negative numbers keep their sign under `bitAnd`. -/
private theorem and_negative {x y : Int64} (hx : x.toInt < 0) (hy : y.toInt < 0) : (x &&& y).toInt < 0 := by
  change x.toBitVec.toInt < 0 at hx
  change y.toBitVec.toInt < 0 at hy
  change (x.toBitVec &&& y.toBitVec).toInt < 0
  have mx := BitVec.msb_eq_toInt (x := x.toBitVec)
  have my := BitVec.msb_eq_toInt (x := y.toBitVec)
  have mb := BitVec.msb_eq_toInt (x := x.toBitVec &&& y.toBitVec)
  rw [BitVec.msb_and, mx, my] at mb
  simp only [hx, hy, decide_true, Bool.and_self] at mb
  exact of_decide_eq_true mb.symm

private theorem and_same (x : Int64) : x &&& x = x := by
  apply Int64.toBitVec_inj.1
  exact BitVec.and_self

private theorem and_ones (x : Int64) : x &&& (-1) = x := by
  apply Int64.toBitVec_inj.1
  change x.toBitVec &&& (-1 : Int64).toBitVec = x.toBitVec
  have : (-1 : Int64).toBitVec = BitVec.allOnes 64 := by decide
  rw [this, BitVec.and_allOnes]

/-- `bitAnd` has a range that starts at zero exactly when no `bitAnd` of the two ranges is negative. When it has none, the
    `bitAnd` of the two low ends is.
    If this is false: `bitAnd` is refused a range although it is never negative, and a valid program is refused; or it
    is given one that starts at zero although a result can be negative.
    Given ha: src/osprey/packages/bounded/src/bounds.ospml#ranged (every range made from two ends passes it and it refuses a low end above the high end; the rest are bounds.ospml#literal, builtins.ospml#anyInt and builtins.ospml#join's hull of two such ranges)
    Given hb: src/osprey/packages/bounded/src/bounds.ospml#ranged (the same, for the second range)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem mask_known {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    (maskKnown aLo bLo = true ↔ ∀ x y, Inside aLo aHi x → Inside bLo bHi y → 0 ≤ (x &&& y).toInt) ∧
    (maskKnown aLo bLo = false ↔ (aLo &&& bLo).toInt < 0) := by
  have code : maskKnown aLo bLo = true ↔ 0 ≤ aLo.toInt ∨ 0 ≤ bLo.toInt := by
    unfold maskKnown
    simp only [Bool.or_eq_true, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, zero_toInt]
  have below := @and_negative aLo bLo
  have left := and_below (x := aLo) bLo
  have right := and_below (x := bLo) aLo
  rw [and_comm bLo aLo] at right
  refine ⟨⟨fun known x y hx hy => (mask_inside known hx hy).1, fun all => ?_⟩, by rw [← Bool.not_eq_true, code]; omega⟩
  have := all aLo bLo ⟨by omega, ha⟩ ⟨by omega, hb⟩
  rw [code]; omega

/-- The first of the two numbers whose `bitAnd` is `maskHigh`: the smaller high end when neither side can be
    negative, the first side's high end when only it cannot, and otherwise `-1`. -/
def maskLeft (aLo aHi bLo bHi : Int64) : Int64 :=
  if 0 ≤ aLo.toInt ∧ 0 ≤ bLo.toInt then min aHi bHi else if 0 ≤ aLo.toInt then aHi else -1

/-- The second of them: the smaller high end, `-1` when only the first side cannot be negative, and otherwise the
    second side's high end. -/
def maskRight (aLo aHi bLo bHi : Int64) : Int64 :=
  if 0 ≤ aLo.toInt ∧ 0 ≤ bLo.toInt then min aHi bHi else if 0 ≤ aLo.toInt then -1 else bHi

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem mask_top {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    (0 ≤ aLo.toInt → 0 ≤ (maskLeft aLo aHi bLo bHi).toInt) ∧ (0 ≤ bLo.toInt → 0 ≤ (maskRight aLo aHi bLo bHi).toInt)
      ∧ (maskLeft aLo aHi bLo bHi).toInt ≤ max aHi.toInt (-1) ∧ (maskRight aLo aHi bLo bHi).toInt ≤ max bHi.toInt (-1)
      ∧ maskLeft aLo aHi bLo bHi &&& maskRight aLo aHi bLo bHi = maskHigh aLo aHi bLo bHi := by
  have minus : (-1 : Int64).toInt = -1 := by decide
  have value := min_toInt aHi bHi
  by_cases a : 0 ≤ aLo.toInt
  · by_cases b : 0 ≤ bLo.toInt
    · have high : maskHigh aLo aHi bLo bHi = min aHi bHi := by simp [maskHigh, Int64.le_iff_toInt_le, zero_toInt, a, b]
      have left : maskLeft aLo aHi bLo bHi = min aHi bHi := by simp [maskLeft, a, b]
      have right : maskRight aLo aHi bLo bHi = min aHi bHi := by simp [maskRight, a, b]
      rw [left, right, high]
      exact ⟨by omega, by omega, by omega, by omega, and_same _⟩
    · have high : maskHigh aLo aHi bLo bHi = aHi := by simp [maskHigh, Int64.le_iff_toInt_le, zero_toInt, a, b]
      have left : maskLeft aLo aHi bLo bHi = aHi := by simp [maskLeft, a, b]
      have right : maskRight aLo aHi bLo bHi = -1 := by simp [maskRight, a, b]
      rw [left, right, high]
      exact ⟨by omega, by omega, by omega, by omega, and_ones _⟩
  · have high : maskHigh aLo aHi bLo bHi = bHi := by simp [maskHigh, Int64.le_iff_toInt_le, zero_toInt, a]
    have left : maskLeft aLo aHi bLo bHi = -1 := by simp [maskLeft, a]
    have right : maskRight aLo aHi bLo bHi = bHi := by simp [maskRight, a]
    rw [left, right, high]
    exact ⟨by omega, by omega, by omega, by omega, by rw [and_comm, and_ones]⟩

/-- `bitAnd` has a range that starts at zero exactly when one side is never negative. Every `bitAnd` then lies between zero and
    `maskHigh`. That reads the two high ends and the sign of each low end, and no smaller number would do for them: two
    numbers with those signs, neither above its side's high end, have exactly that `bitAnd`. The two are named: `maskLeft` and
    `maskRight`. A side that can be negative may be `-1` even where its high end lies below that, so for such a side the range
    can be wider than needed.
    If this is false: a `bitAnd` can lie outside the range that `@osprey/bounded` works out for it, and an argument outside
    the bound you wrote is accepted; or it gets no range, or one wider than any `bitAnd` of such numbers reaches, and a valid
    program is refused.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand)
    Given claim: src/osprey/packages/bounded/src/builtins.ospml#bitAndInterval (it hands `maskHigh` over only with the answer of `maskKnown`, which says no exactly when both low ends are negative; without it bounds.ospml#ranged makes no range)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem mask_exact {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (maskKnown aLo bLo = true ↔ 0 ≤ aLo.toInt ∨ 0 ≤ bLo.toInt) ∧
    ((aLo.toInt < 0 ∧ bLo.toInt < 0) ∨ (0 ≤ (x &&& y).toInt ∧ (x &&& y).toInt ≤ (maskHigh aLo aHi bLo bHi).toInt)) ∧
    ((aLo.toInt < 0 ∨ 0 ≤ (maskLeft aLo aHi bLo bHi).toInt) ∧ (bLo.toInt < 0 ∨ 0 ≤ (maskRight aLo aHi bLo bHi).toInt)
      ∧ (maskLeft aLo aHi bLo bHi).toInt ≤ max aHi.toInt (-1) ∧ (maskRight aLo aHi bLo bHi).toInt ≤ max bHi.toInt (-1)
      ∧ maskLeft aLo aHi bLo bHi &&& maskRight aLo aHi bLo bHi = maskHigh aLo aHi bLo bHi) := by
  have code : maskKnown aLo bLo = true ↔ 0 ≤ aLo.toInt ∨ 0 ≤ bLo.toInt := by
    unfold maskKnown
    simp only [Bool.or_eq_true, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, zero_toInt]
  have ⟨left, right, rest⟩ := mask_top (Int.le_trans hx.1 hx.2) (Int.le_trans hy.1 hy.2)
  refine ⟨code, ?_, by omega, by omega, rest⟩
  by_cases one : 0 ≤ aLo.toInt ∨ 0 ≤ bLo.toInt
  · exact .inr (mask_inside (code.2 one) hx hy)
  · exact .inl (by omega)

-- ============================================================================
-- What a comparison tells about its two sides
-- ============================================================================

/-- What the six relations mean. Two numbers differ when one is below the other. -/
def Holds (relation : Int64) (x y : Int) : Prop :=
  if relation = 0 then x < y
  else if relation = 1 then x ≤ y
  else if relation = 2 then x > y
  else if relation = 3 then x ≥ y
  else if relation = 4 then x = y
  else x < y ∨ y < x

/-- The numbers that stand for the six comparisons. -/
def IsRelation (relation : Int64) : Prop := relation ∈ ([0, 1, 2, 3, 4, 5] : List Int64)

private theorem six {relation : Int64} {P : Int64 → Prop} (is : IsRelation relation)
    (h0 : P 0) (h1 : P 1) (h2 : P 2) (h3 : P 3) (h4 : P 4) (h5 : P 5) : P relation := by
  simp only [IsRelation, List.mem_cons, List.not_mem_nil, or_false] at is
  rcases is with h | h | h | h | h | h <;> subst h <;> assumption

/-- The negated comparison is one of the six, and holds exactly when the comparison does not, whatever number comes in.
    If this is false: the `else` branch of a comparison is narrowed by the wrong comparison, and a value is taken to be in a range it is not in.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem negated_iff (relation : Int64) (x y : Int) :
    IsRelation (negated relation) ∧ (Holds (negated relation) x y ↔ ¬ Holds relation x y) := by
  unfold negated Holds IsRelation
  by_cases h0 : relation = 0
  · subst h0; simp
  by_cases h1 : relation = 1
  · subst h1; simp
  by_cases h2 : relation = 2
  · subst h2; simp
  by_cases h3 : relation = 3
  · subst h3; simp
  by_cases h4 : relation = 4
  · subst h4; simp; omega
  simp [h0, h1, h2, h3, h4]; omega

/-- The flipped comparison says the same of its sides swapped, whatever number comes in, and it is one of the six exactly when that number is.
    If this is false: a comparison written with its sides swapped narrows the wrong way, and a value is taken to be in a range it is not in.
    CONSTRUCTED, NOT YET PROVEN. -/
theorem flipped_iff (relation : Int64) (x y : Int) :
    (IsRelation (flipped relation) ↔ IsRelation relation) ∧ (Holds (flipped relation) y x ↔ Holds relation x y) := by
  unfold flipped Holds IsRelation
  by_cases h0 : relation = 0
  · subst h0; simp
  by_cases h1 : relation = 1
  · subst h1; simp
  by_cases h2 : relation = 2
  · subst h2; simp
  by_cases h3 : relation = 3
  · subst h3; simp
  by_cases h4 : relation = 4
  · subst h4; simp; omega
  simp [h0, h1, h2, h3, h4]; omega

/-- What `narrowedLow` answers, as numbers.
    CONSTRUCTED, NOT YET PROVEN. -/
private theorem low_toInt {relation : Int64} (is : IsRelation relation) (aLo aHi bLo bHi : Int64) :
    (narrowedLow relation aLo aHi bLo bHi).toInt =
      if relation = 2 then (if bLo.toInt < 2 ^ 63 - 1 then max aLo.toInt (bLo.toInt + 1) else aLo.toInt)
      else if relation = 3 ∨ relation = 4 then max aLo.toInt bLo.toInt
      else if relation = 5 ∧ bLo.toInt = bHi.toInt ∧ bLo.toInt = aLo.toInt ∧ aLo.toInt < aHi.toInt then aLo.toInt + 1
      else aLo.toInt := by
  have next (n : Int64) : n.toInt < 2 ^ 63 - 1 → (n + 1).toInt = n.toInt + 1 := fun h => by
    have := fits n; unfold Fits at this
    rw [toInt_add (by rw [one_toInt]; unfold Fits; omega), one_toInt]
  have na := next aLo; have nb := next bLo; have ha := fits aHi; unfold Fits at ha
  apply six (P := fun r => (narrowedLow r aLo aHi bLo bHi).toInt = _) is <;>
    simp [narrowedLow, eq_toInt, Int64.lt_iff_toInt_lt, highest_toInt] <;> (repeat' split) <;>
    (try rw [max_toInt]) <;> omega

/-- What `narrowedHigh` answers, as numbers.
    CONSTRUCTED, NOT YET PROVEN. -/
private theorem high_toInt {relation : Int64} (is : IsRelation relation) (aLo aHi bLo bHi : Int64) :
    (narrowedHigh relation aLo aHi bLo bHi).toInt =
      if relation = 0 then (if -2 ^ 63 < bHi.toInt then min aHi.toInt (bHi.toInt - 1) else aHi.toInt)
      else if relation = 1 ∨ relation = 4 then min aHi.toInt bHi.toInt
      else if relation = 5 ∧ bLo.toInt = bHi.toInt ∧ bHi.toInt = aHi.toInt ∧ aLo.toInt < aHi.toInt then aHi.toInt - 1
      else aHi.toInt := by
  have last (n : Int64) : -2 ^ 63 < n.toInt → (n - 1).toInt = n.toInt - 1 := fun h => by
    have := fits n; unfold Fits at this
    rw [toInt_sub (by rw [one_toInt]; unfold Fits; omega), one_toInt]
  have na := last aHi; have nb := last bHi; have ha := fits aLo; unfold Fits at ha
  apply six (P := fun r => (narrowedHigh r aLo aHi bLo bHi).toInt = _) is <;>
    simp [narrowedHigh, eq_toInt, Int64.lt_iff_toInt_lt] <;> (repeat' split) <;>
    (try rw [min_toInt]) <;> omega

-- WEAK: stays true when `narrowedHigh` just hands back `aHi`, or when `narrowedLow` just hands back `aLo`.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem narrowed_inside {relation aLo aHi bLo bHi x y : Int64}
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) (h : Holds relation x.toInt y.toInt) :
    Inside (narrowedLow relation aLo aHi bLo bHi) (narrowedHigh relation aLo aHi bLo bHi) x := by
  by_cases is : IsRelation relation
  · unfold Inside at *
    rw [low_toInt is, high_toInt is]
    have := fits x; have := fits y; unfold Fits at *
    revert h
    apply six (P := fun r => Holds r x.toInt y.toInt → _ ≤ x.toInt ∧ x.toInt ≤ _) is <;> simp [Holds] <;> omega
  · simp only [IsRelation, List.mem_cons, List.not_mem_nil, or_false, not_or] at is
    simpa [narrowedLow, narrowedHigh, is] using hx

/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem narrowed_ends {relation aLo aHi bLo bHi x y : Int64} (is : IsRelation relation)
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) (h : Holds relation x.toInt y.toInt) :
    (Inside bLo bHi bLo ∧ Inside bLo bHi bHi)
      ∧ (Holds relation (narrowedLow relation aLo aHi bLo bHi).toInt bLo.toInt
        ∨ Holds relation (narrowedLow relation aLo aHi bLo bHi).toInt bHi.toInt
        ∨ Inside bLo bHi (narrowedLow relation aLo aHi bLo bHi)
          ∧ Holds relation (narrowedLow relation aLo aHi bLo bHi).toInt (narrowedLow relation aLo aHi bLo bHi).toInt)
      ∧ (Holds relation (narrowedHigh relation aLo aHi bLo bHi).toInt bLo.toInt
        ∨ Holds relation (narrowedHigh relation aLo aHi bLo bHi).toInt bHi.toInt
        ∨ Inside bLo bHi (narrowedHigh relation aLo aHi bLo bHi)
          ∧ Holds relation (narrowedHigh relation aLo aHi bLo bHi).toInt (narrowedHigh relation aLo aHi bLo bHi).toInt) := by
  have := fits x; have := fits y
  refine ⟨by unfold Inside at *; omega, ?_, ?_⟩ <;> unfold Inside Fits at * <;>
    simp only [low_toInt is, high_toInt is] <;> revert h <;>
    apply six (P := fun r => Holds r x.toInt y.toInt → Holds r _ _ ∨ Holds r _ _ ∨ _ ∧ Holds r _ _) is <;>
    simp [Holds] <;> omega

-- WEAK: stays true when `narrowedHigh` just hands back `aHi`, or when `narrowedLow` just hands back `aLo`.
/-- CONSTRUCTED, NOT YET PROVEN. -/
private theorem narrowed_within {aLo aHi : Int64} (relation bLo bHi : Int64) :
    aLo.toInt ≤ (narrowedLow relation aLo aHi bLo bHi).toInt ∧ (narrowedHigh relation aLo aHi bLo bHi).toInt ≤ aHi.toInt := by
  by_cases is : IsRelation relation
  · rw [low_toInt is, high_toInt is]
    constructor <;> (repeat' split) <;> omega
  · simp only [IsRelation, List.mem_cons, List.not_mem_nil, or_false, not_or] at is
    simp [narrowedLow, narrowedHigh, is]

/-- No number that satisfies the comparison is lost, and nothing more is kept than that. The narrowed interval never reaches
    past the one it is made from. Each side keeps every number that some
    number of the other side allows. When the comparison can hold at all, both ends of the narrowed interval satisfy it with a
    number of the other side, which is named: one of its two ends or, for `==`, the narrowed end itself. A number that stands
    for none of the six comparisons is never handed over, and loses no number either.
    If this is false: inside a branch `@osprey/bounded` leaves out a number the value can really have, and accepts an argument
    outside the bound you wrote; or it keeps numbers that the comparison rules out, and a valid program is refused for a value
    it can never have.
    Given hx: src/osprey/packages/bounded/src/narrow.ospml#tighten (the range the scope holds for the name, or any int)
    Given hy: src/osprey/packages/bounded/src/narrow.ospml#refineSide (the range the checker worked out for the other side)
    Given h: src/osprey/packages/bounded/src/narrow.ospml#truthBinary (it narrows only inside the branch where the comparison held; falsityBinary hands over the negated one, see negated_iff)
    Given claim: src/osprey/packages/bounded/src/narrow.ospml#relationOf (every number that it answers stands for one of the six comparisons, and negated_iff and flipped_iff keep it one)
    CONSTRUCTED, NOT YET PROVEN. -/
theorem narrowed_exact {relation aLo aHi bLo bHi x y : Int64}
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) (h : Holds relation x.toInt y.toInt) :
    Inside (narrowedLow relation aLo aHi bLo bHi) (narrowedHigh relation aLo aHi bLo bHi) x ∧
    (aLo.toInt ≤ (narrowedLow relation aLo aHi bLo bHi).toInt ∧ (narrowedHigh relation aLo aHi bLo bHi).toInt ≤ aHi.toInt) ∧
    (¬ IsRelation relation ∨
    (Inside bLo bHi bLo ∧ Inside bLo bHi bHi)
      ∧ (Holds relation (narrowedLow relation aLo aHi bLo bHi).toInt bLo.toInt
        ∨ Holds relation (narrowedLow relation aLo aHi bLo bHi).toInt bHi.toInt
        ∨ Inside bLo bHi (narrowedLow relation aLo aHi bLo bHi)
          ∧ Holds relation (narrowedLow relation aLo aHi bLo bHi).toInt (narrowedLow relation aLo aHi bLo bHi).toInt)
      ∧ (Holds relation (narrowedHigh relation aLo aHi bLo bHi).toInt bLo.toInt
        ∨ Holds relation (narrowedHigh relation aLo aHi bLo bHi).toInt bHi.toInt
        ∨ Inside bLo bHi (narrowedHigh relation aLo aHi bLo bHi)
          ∧ Holds relation (narrowedHigh relation aLo aHi bLo bHi).toInt (narrowedHigh relation aLo aHi bLo bHi).toInt)) := by
  refine ⟨narrowed_inside hx hy h, narrowed_within .., ?_⟩
  by_cases is : IsRelation relation
  · exact .inr (narrowed_ends is hx hy h)
  · exact .inl is

end bounded.IntervalMathProofs
