/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import interval_math
import Int64Facts

/-!
  What the interval rules of `@osprey/bounded` answer, for every `int` ([CORRECT-BY-CONSTRUCTION],
  [MATH-CODE]). This file imports `src/osprey/packages/bounded/src/interval_math.lean`, the one
  that `osprey math` compiles into `bounded::IntervalMath`, so a wrong rule there fails here.
  `make _test_interval_proofs` checks it on every CI run.

  Each range is sound (it holds every answer) and, where it says so, exact (both its ends are
  answers; for `*` an answer is the product held at the ends of `int`, see `product_exact`). The theorems on `intDiv`, `%`
  and `bitAnd` also say exactly when there is a range. `quotientKnown` and `remainderKnown` refuse some that could be given:
  divisors below zero and, for `%`, dividends below zero. That is safe, and refuses programs that could pass. The high ends
  of `%` and `bitAnd` are the least that fit what they read (`remainder_exact`, `mask_exact`). Trusted: Lean, the generator with the meaning it gives each `Int64` operation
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
    with a wrapped number, and accepts an argument outside the bound you wrote. -/
theorem sumFits_iff (a b : Int64) : sumFits a b = true ↔ Fits (a.toInt + b.toInt) := sum_check a b

/-- If this is false: `@osprey/bounded` takes a difference that overflows for one that fits, works out the end of
    its range with a wrapped number, and accepts an argument outside the bound you wrote. -/
theorem differenceFits_iff (a b : Int64) : differenceFits a b = true ↔ Fits (a.toInt - b.toInt) :=
  difference_check a b

/-- If this is false: `@osprey/bounded` takes a product that overflows for one that fits, works out the end of its
    range with a wrapped number, and accepts an argument outside the bound you wrote. -/
theorem productFits_iff (a b : Int64) : productFits a b = true ↔ Fits (a.toInt * b.toInt) := product_check a b

/-- If this is false: an end of a range is a wrapped number and not the sum held at the ends of `int`, so a value is accepted as in range when it is not. -/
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

/-- If this is false: an end of a range is a wrapped number and not the difference held at the ends of `int`, so a value is accepted as in range when it is not. -/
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
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand) -/
theorem sum_range {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (cappedSum aLo bLo).toInt ≤ held (x.toInt + y.toInt) ∧ held (x.toInt + y.toInt) ≤ (cappedSum aHi bHi).toInt := by
  unfold Inside at *
  rw [cappedSum_held, cappedSum_held]
  exact ⟨held_mono (by omega), held_mono (by omega)⟩

/-- `+` has a range exactly when no sum overflows.
    If this is false: `+` is given a range although a sum can overflow, or is refused one although none can.
    Given ha: src/osprey/packages/bounded/src/bounds.ospml#ranged (every range made from two ends passes it and it refuses a low end above the high end; the rest are bounds.ospml#literal, builtins.ospml#anyInt and builtins.ospml#join's hull of two such ranges)
    Given hb: src/osprey/packages/bounded/src/bounds.ospml#ranged (the same, for the second range) -/
theorem sum_known {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    sumKnown aLo aHi bLo bHi = true ↔ ∀ x y, Inside aLo aHi x → Inside bLo bHi y → Fits (x.toInt + y.toInt) := by
  unfold sumKnown
  rw [Bool.and_eq_true, sumFits_iff, sumFits_iff]
  constructor
  · intro ⟨low, high⟩ x y hx hy
    unfold Inside Fits at *; omega
  · intro all
    exact ⟨all _ _ ⟨by omega, ha⟩ ⟨by omega, hb⟩, all _ _ ⟨ha, by omega⟩ ⟨hb, by omega⟩⟩

/-- [`satSub`] Every held difference lies between those of the opposite ends.
    If this is false: a difference can lie outside the range that `@osprey/bounded` works out for it, and an
    argument outside the bound you wrote is accepted.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand) -/
theorem difference_range {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (cappedDifference aLo bHi).toInt ≤ held (x.toInt - y.toInt)
      ∧ held (x.toInt - y.toInt) ≤ (cappedDifference aHi bLo).toInt := by
  unfold Inside at *
  rw [cappedDifference_held, cappedDifference_held]
  exact ⟨held_mono (by omega), held_mono (by omega)⟩

/-- `-` has a range exactly when no difference overflows.
    If this is false: `-` is given a range although a difference can overflow, or is refused one although none can.
    Given ha: src/osprey/packages/bounded/src/bounds.ospml#ranged (every range made from two ends passes it and it refuses a low end above the high end; the rest are bounds.ospml#literal, builtins.ospml#anyInt and builtins.ospml#join's hull of two such ranges)
    Given hb: src/osprey/packages/bounded/src/bounds.ospml#ranged (the same, for the second range) -/
theorem difference_known {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    differenceKnown aLo aHi bLo bHi = true ↔
      ∀ x y, Inside aLo aHi x → Inside bLo bHi y → Fits (x.toInt - y.toInt) := by
  unfold differenceKnown
  rw [Bool.and_eq_true, differenceFits_iff, differenceFits_iff]
  constructor
  · intro ⟨low, high⟩ x y hx hy
    unfold Inside Fits at *; omega
  · intro all
    exact ⟨all _ _ ⟨by omega, ha⟩ ⟨hb, by omega⟩, all _ _ ⟨ha, by omega⟩ ⟨by omega, hb⟩⟩

private theorem least_toInt (a b c d : Int64) :
    (least a b c d).toInt = min (min a.toInt b.toInt) (min c.toInt d.toInt) := by
  unfold least; simp only [min_toInt]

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
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand) -/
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

/-- `*` has a range exactly when no product overflows.
    If this is false: `*` is given a range although a product can overflow, or is refused one although none can.
    Given ha: src/osprey/packages/bounded/src/bounds.ospml#ranged (every range made from two ends passes it and it refuses a low end above the high end; the rest are bounds.ospml#literal, builtins.ospml#anyInt and builtins.ospml#join's hull of two such ranges)
    Given hb: src/osprey/packages/bounded/src/bounds.ospml#ranged (the same, for the second range) -/
theorem product_known {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    productKnown aLo aHi bLo bHi = true ↔ ∀ x y, Inside aLo aHi x → Inside bLo bHi y → Fits (x.toInt * y.toInt) := by
  unfold productKnown
  simp only [Bool.and_eq_true, productFits_iff]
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

/-- One interval covers another exactly when it holds each of its numbers.
    If this is false: a value is accepted where a narrower range is required although some of its numbers lie outside it.
    Given hb: src/osprey/packages/bounded/src/bounds.ospml#ranged (every range made from two ends passes it and it refuses a low end above the high end; the rest are bounds.ospml#literal, builtins.ospml#anyInt and builtins.ospml#join's hull of two such ranges) -/
theorem covers_iff {aLo aHi bLo bHi : Int64} (hb : bLo.toInt ≤ bHi.toInt) :
    covers aLo aHi bLo bHi = true ↔ ∀ x, Inside bLo bHi x → Inside aLo aHi x := by
  unfold covers Inside
  rw [Bool.and_eq_true, decide_eq_true_iff, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, Int64.le_iff_toInt_le]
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

private theorem quotientKnown_iff (bLo bHi : Int64) :
    quotientKnown bLo bHi = true ↔ 1 ≤ bLo.toInt ∧ bLo.toInt ≤ bHi.toInt := by
  unfold quotientKnown
  rw [Bool.and_eq_true, decide_eq_true_iff, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, Int64.le_iff_toInt_le, one_toInt]

private theorem quotient_inside {aLo aHi bLo bHi x y : Int64} (known : quotientKnown bLo bHi = true)
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (quotientLow aLo bLo bHi).toInt ≤ x.toInt.tdiv y.toInt ∧ x.toInt.tdiv y.toInt ≤ (quotientHigh aHi bLo bHi).toInt := by
  have ⟨one, order⟩ := (quotientKnown_iff bLo bHi).1 known
  unfold Inside at *
  unfold quotientLow quotientHigh
  rw [min_toInt, max_toInt, toInt_div (by omega), toInt_div (by omega), toInt_div (by omega), toInt_div (by omega)]
  have := tdiv_between (n := aLo.toInt) one hy.1 hy.2
  have := tdiv_between (n := aHi.toInt) one hy.1 hy.2
  have := Int.tdiv_le_tdiv (c := y.toInt) (by omega) hx.1
  have := Int.tdiv_le_tdiv (c := y.toInt) (by omega) hx.2
  omega

private theorem quotient_ends {aLo aHi bLo bHi : Int64} (known : quotientKnown bLo bHi = true) (ha : aLo.toInt ≤ aHi.toInt) :
    (Inside aLo aHi aLo ∧ Inside aLo aHi aHi ∧ Inside bLo bHi bLo ∧ Inside bLo bHi bHi)
      ∧ ((quotientLow aLo bLo bHi).toInt = aLo.toInt.tdiv bLo.toInt
        ∨ (quotientLow aLo bLo bHi).toInt = aLo.toInt.tdiv bHi.toInt)
      ∧ ((quotientHigh aHi bLo bHi).toInt = aHi.toInt.tdiv bLo.toInt
        ∨ (quotientHigh aHi bLo bHi).toInt = aHi.toInt.tdiv bHi.toInt) := by
  have ⟨one, order⟩ := (quotientKnown_iff bLo bHi).1 known
  refine ⟨⟨⟨by omega, ha⟩, ⟨ha, by omega⟩, ⟨by omega, order⟩, ⟨order, by omega⟩⟩, ?_⟩
  unfold quotientLow quotientHigh
  rw [min_toInt, max_toInt, toInt_div (by omega), toInt_div (by omega), toInt_div (by omega), toInt_div (by omega)]
  omega

/-- `intDiv` has a range exactly when the divisors start at one or above. A divisor that can be zero or less gets none. Every
    quotient lies in the range, and both its ends are quotients, of numbers that are named: the low end divides the dividend's
    low end by an end of the divisor's interval, the high end divides its high end by one, and all four are numbers of the
    intervals.
    If this is false: an `intDiv` can lie outside the range that `@osprey/bounded` works out for it, and an argument outside
    the bound you wrote is accepted; or it gets no range, or one wider than any quotient reaches, and a valid program is refused.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand) -/
theorem quotient_exact {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    quotientKnown bLo bHi = true ↔ 1 ≤ bLo.toInt ∧
      ((quotientLow aLo bLo bHi).toInt ≤ x.toInt.tdiv y.toInt ∧ x.toInt.tdiv y.toInt ≤ (quotientHigh aHi bLo bHi).toInt) ∧
    (Inside aLo aHi aLo ∧ Inside aLo aHi aHi ∧ Inside bLo bHi bLo ∧ Inside bLo bHi bHi)
      ∧ ((quotientLow aLo bLo bHi).toInt = aLo.toInt.tdiv bLo.toInt
        ∨ (quotientLow aLo bLo bHi).toInt = aLo.toInt.tdiv bHi.toInt)
      ∧ ((quotientHigh aHi bLo bHi).toInt = aHi.toInt.tdiv bLo.toInt
        ∨ (quotientHigh aHi bLo bHi).toInt = aHi.toInt.tdiv bHi.toInt) :=
  ⟨fun known => ⟨((quotientKnown_iff bLo bHi).1 known).1, quotient_inside known hx hy,
      quotient_ends known (Int.le_trans hx.1 hx.2)⟩,
    fun right => (quotientKnown_iff bLo bHi).2 ⟨right.1, Int.le_trans hy.1 hy.2⟩⟩

/-- The two ends that `intDiv` gets are the ends of its quotients: every quotient lies between them, and each is itself a
    quotient of numbers of the two intervals.
    If this is false: an argument outside the bound you wrote is accepted, or a valid program is refused.
    Given known: src/osprey/packages/bounded/src/builtins.ospml#intDivBound (it asks `quotientKnown` in the same call, and `Bounds::ranged` gives no range where the answer is no)
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (as for quotient_exact)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (as for quotient_exact) -/
theorem quotient_ends_are_reached {aLo aHi bLo bHi x y : Int64} (known : quotientKnown bLo bHi = true)
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    ((quotientLow aLo bLo bHi).toInt ≤ x.toInt.tdiv y.toInt ∧ x.toInt.tdiv y.toInt ≤ (quotientHigh aHi bLo bHi).toInt) ∧
      (∃ a b, Inside aLo aHi a ∧ Inside bLo bHi b ∧ (quotientLow aLo bLo bHi).toInt = a.toInt.tdiv b.toInt) ∧
      ∃ a b, Inside aLo aHi a ∧ Inside bLo bHi b ∧ (quotientHigh aHi bLo bHi).toInt = a.toInt.tdiv b.toInt := by
  have ⟨⟨la, ha, lb, hb⟩, low, high⟩ := quotient_ends known (Int.le_trans hx.1 hx.2)
  exact ⟨quotient_inside known hx hy, low.elim (⟨_, _, la, lb, ·⟩) (⟨_, _, la, hb, ·⟩),
    high.elim (⟨_, _, ha, lb, ·⟩) (⟨_, _, ha, hb, ·⟩)⟩

private theorem remainder_top {aLo aHi bLo bHi : Int64} (known : remainderKnown aLo bLo bHi = true)
    (ha : aLo.toInt ≤ aHi.toInt) :
    0 ≤ (remainderHigh aHi bHi).toInt ∧ (remainderHigh aHi bHi).toInt ≤ aHi.toInt ∧ 1 ≤ bHi.toInt
      ∧ (remainderHigh aHi bHi).toInt.tmod bHi.toInt = (remainderHigh aHi bHi).toInt := by
  unfold remainderKnown at known
  simp only [Bool.and_eq_true, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, zero_toInt, one_toInt] at known
  have := fits bHi
  have value : (remainderHigh aHi bHi).toInt = min aHi.toInt (bHi.toInt - 1) := by
    unfold remainderHigh
    rw [min_toInt, toInt_sub (by rw [one_toInt]; unfold Fits at *; omega), one_toInt]
  refine ⟨by omega, by omega, by omega, ?_⟩
  rw [Int.tmod_eq_emod_of_nonneg (by omega)]
  exact Int.emod_eq_of_lt (by omega) (by omega)

private theorem remainder_inside {aLo aHi bLo bHi x y : Int64} (known : remainderKnown aLo bLo bHi = true)
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    0 ≤ x.toInt.tmod y.toInt ∧ x.toInt.tmod y.toInt ≤ (remainderHigh aHi bHi).toInt := by
  unfold remainderKnown at known
  simp only [Bool.and_eq_true, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, zero_toInt, one_toInt] at known
  unfold Inside at *
  have := fits bHi
  unfold remainderHigh
  rw [min_toInt, toInt_sub (by rw [one_toInt]; unfold Fits at *; omega), one_toInt]
  rw [Int.tmod_eq_emod_of_nonneg (by omega)]
  have := Int.emod_nonneg x.toInt (b := y.toInt) (by omega)
  have := Int.emod_lt_of_pos x.toInt (b := y.toInt) (by omega)
  have := Int.emod_add_mul_ediv x.toInt y.toInt
  have := Int.mul_nonneg (a := y.toInt) (b := x.toInt / y.toInt) (by omega) (Int.ediv_nonneg (by omega) (by omega))
  omega

/-- `%` has a range that starts at zero exactly when no dividend is below zero and the divisors start at one or above. Every
    remainder lies between zero and `remainderHigh`. That reads only the two high ends, and no smaller number would do for
    them: a dividend from zero to `aHi` and a divisor from one to `bHi` have exactly that remainder. The two are named:
    `remainderHigh` itself, which is such a dividend, divided by `bHi`.
    If this is false: a `%` can lie outside the range that `@osprey/bounded` works out for it, and an argument outside the
    bound you wrote is accepted; or it gets no range, or one wider than any remainder below those ends reaches, and a valid
    program is refused.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand) -/
theorem remainder_exact {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    remainderKnown aLo bLo bHi = true ↔ (0 ≤ aLo.toInt ∧ 1 ≤ bLo.toInt) ∧
      (0 ≤ x.toInt.tmod y.toInt ∧ x.toInt.tmod y.toInt ≤ (remainderHigh aHi bHi).toInt) ∧
      0 ≤ (remainderHigh aHi bHi).toInt ∧ (remainderHigh aHi bHi).toInt ≤ aHi.toInt ∧ 1 ≤ bHi.toInt
      ∧ (remainderHigh aHi bHi).toInt.tmod bHi.toInt = (remainderHigh aHi bHi).toInt := by
  have code : remainderKnown aLo bLo bHi = true ↔ (0 ≤ aLo.toInt ∧ 1 ≤ bLo.toInt) ∧ 1 ≤ bHi.toInt := by
    unfold remainderKnown
    simp only [Bool.and_eq_true, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, zero_toInt, one_toInt]
  refine ⟨fun known => ⟨(code.1 known).1, remainder_inside known hx hy, remainder_top known (Int.le_trans hx.1 hx.2)⟩,
    fun right => code.2 ⟨right.1, ?_⟩⟩
  have := right.1.2; have := hy.1; have := hy.2; omega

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

/-- `bitAnd` has a range that starts at zero exactly when no `bitAnd` of the two ranges is negative.
    If this is false: `bitAnd` is refused a range although it is never negative, and a valid program is refused; or it
    is given one that starts at zero although a result can be negative.
    Given ha: src/osprey/packages/bounded/src/bounds.ospml#ranged (every range made from two ends passes it and it refuses a low end above the high end; the rest are bounds.ospml#literal, builtins.ospml#anyInt and builtins.ospml#join's hull of two such ranges)
    Given hb: src/osprey/packages/bounded/src/bounds.ospml#ranged (the same, for the second range) -/
theorem mask_known {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    maskKnown aLo bLo = true ↔ ∀ x y, Inside aLo aHi x → Inside bLo bHi y → 0 ≤ (x &&& y).toInt := by
  constructor
  · intro known x y hx hy
    exact (mask_inside known hx hy).1
  · intro all
    unfold maskKnown
    simp only [Bool.or_eq_true, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, zero_toInt]
    have := all aLo bLo ⟨by omega, ha⟩ ⟨by omega, hb⟩
    have := @and_negative aLo bLo
    omega

/-- The first of the two numbers whose `bitAnd` is `maskHigh`: the smaller high end when neither side can be
    negative, the first side's high end when only it cannot, and otherwise `-1`. -/
def maskLeft (aLo aHi bLo bHi : Int64) : Int64 :=
  if 0 ≤ aLo.toInt ∧ 0 ≤ bLo.toInt then min aHi bHi else if 0 ≤ aLo.toInt then aHi else -1

/-- The second of them: the smaller high end, `-1` when only the first side cannot be negative, and otherwise the
    second side's high end. -/
def maskRight (aLo aHi bLo bHi : Int64) : Int64 :=
  if 0 ≤ aLo.toInt ∧ 0 ≤ bLo.toInt then min aHi bHi else if 0 ≤ aLo.toInt then -1 else bHi

private theorem mask_top {aLo aHi bLo bHi : Int64} (known : maskKnown aLo bLo = true)
    (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    (0 ≤ aLo.toInt → 0 ≤ (maskLeft aLo aHi bLo bHi).toInt) ∧ (0 ≤ bLo.toInt → 0 ≤ (maskRight aLo aHi bLo bHi).toInt)
      ∧ (maskLeft aLo aHi bLo bHi).toInt ≤ max aHi.toInt (-1) ∧ (maskRight aLo aHi bLo bHi).toInt ≤ max bHi.toInt (-1)
      ∧ maskLeft aLo aHi bLo bHi &&& maskRight aLo aHi bLo bHi = maskHigh aLo aHi bLo bHi := by
  have minus : (-1 : Int64).toInt = -1 := by decide
  have value := min_toInt aHi bHi
  have one : 0 ≤ aLo.toInt ∨ 0 ≤ bLo.toInt := by
    simpa [maskKnown, Int64.le_iff_toInt_le, zero_toInt] using known
  by_cases a : 0 ≤ aLo.toInt <;> by_cases b : 0 ≤ bLo.toInt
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
  · have high : maskHigh aLo aHi bLo bHi = bHi := by simp [maskHigh, Int64.le_iff_toInt_le, zero_toInt, a, b]
    have left : maskLeft aLo aHi bLo bHi = -1 := by simp [maskLeft, a, b]
    have right : maskRight aLo aHi bLo bHi = bHi := by simp [maskRight, a, b]
    rw [left, right, high]
    exact ⟨by omega, by omega, by omega, by omega, by rw [and_comm, and_ones]⟩
  · omega

/-- `bitAnd` has a range that starts at zero exactly when one side is never negative. Every `bitAnd` lies between zero and
    `maskHigh`. That reads the two high ends and the sign of each low end, and no smaller number would do for them: two
    numbers with those signs, neither above its side's high end, have exactly that `bitAnd`. The two are named: `maskLeft` and
    `maskRight`. A side that can be negative may be `-1` even where its high end lies below that, so for such a side the range
    can be wider than needed.
    If this is false: a `bitAnd` can lie outside the range that `@osprey/bounded` works out for it, and an argument outside
    the bound you wrote is accepted; or it gets no range, or one wider than any `bitAnd` of such numbers reaches, and a valid
    program is refused.
    Given hx: src/osprey/packages/bounded/src/intervals.ospml#at (the range the checker holds for the left operand: a literal's, an annotation's that calls.ospml#compare holds every argument to, or one that these theorems give)
    Given hy: src/osprey/packages/bounded/src/intervals.ospml#at (the same, for the right operand) -/
theorem mask_exact {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    maskKnown aLo bLo = true ↔ (0 ≤ aLo.toInt ∨ 0 ≤ bLo.toInt) ∧
      (0 ≤ (x &&& y).toInt ∧ (x &&& y).toInt ≤ (maskHigh aLo aHi bLo bHi).toInt) ∧
      (aLo.toInt < 0 ∨ 0 ≤ (maskLeft aLo aHi bLo bHi).toInt) ∧ (bLo.toInt < 0 ∨ 0 ≤ (maskRight aLo aHi bLo bHi).toInt)
      ∧ (maskLeft aLo aHi bLo bHi).toInt ≤ max aHi.toInt (-1) ∧ (maskRight aLo aHi bLo bHi).toInt ≤ max bHi.toInt (-1)
      ∧ maskLeft aLo aHi bLo bHi &&& maskRight aLo aHi bLo bHi = maskHigh aLo aHi bLo bHi := by
  have code : maskKnown aLo bLo = true ↔ 0 ≤ aLo.toInt ∨ 0 ≤ bLo.toInt := by
    unfold maskKnown
    simp only [Bool.or_eq_true, decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, zero_toInt]
  refine ⟨fun known => ?_, fun right => code.2 right.1⟩
  have ⟨left, right, rest⟩ := mask_top known (Int.le_trans hx.1 hx.2) (Int.le_trans hy.1 hy.2)
  exact ⟨code.1 known, mask_inside known hx hy, by omega, by omega, rest⟩

-- ============================================================================
-- What a comparison tells about its two sides
-- ============================================================================

/-- What the six relations mean. -/
def Holds (relation : Int64) (x y : Int) : Prop :=
  if relation = 0 then x < y
  else if relation = 1 then x ≤ y
  else if relation = 2 then x > y
  else if relation = 3 then x ≥ y
  else if relation = 4 then x = y
  else x ≠ y

/-- The numbers that stand for the six comparisons. -/
def IsRelation (relation : Int64) : Prop := relation ∈ ([0, 1, 2, 3, 4, 5] : List Int64)

private theorem six {relation : Int64} {P : Int64 → Prop} (is : IsRelation relation)
    (h0 : P 0) (h1 : P 1) (h2 : P 2) (h3 : P 3) (h4 : P 4) (h5 : P 5) : P relation := by
  simp only [IsRelation, List.mem_cons, List.not_mem_nil, or_false] at is
  rcases is with h | h | h | h | h | h <;> subst h <;> assumption

/-- The negated comparison is one of the six, and holds exactly when the comparison does not, whatever number comes in.
    If this is false: the `else` branch of a comparison is narrowed by the wrong comparison, and a value is taken to be in a range it is not in. -/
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
  · subst h4; simp
  simp [h0, h1, h2, h3, h4]

/-- The flipped comparison says the same of its sides swapped, whatever number comes in, and one of the six stays one.
    If this is false: a comparison written with its sides swapped narrows the wrong way, and a value is taken to be in a range it is not in. -/
theorem flipped_iff (relation : Int64) (x y : Int) :
    (IsRelation relation → IsRelation (flipped relation)) ∧ (Holds (flipped relation) y x ↔ Holds relation x y) := by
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

/-- What `narrowedLow` answers, as numbers. -/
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

/-- What `narrowedHigh` answers, as numbers. -/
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

/-- No number that satisfies the comparison is lost, and nothing more is kept than that. Each side keeps every number that some
    number of the other side allows. When the comparison can hold at all, both ends of the narrowed interval satisfy it with a
    number of the other side, which is named: one of its two ends or, for `==`, the narrowed end itself. A number that stands
    for none of the six comparisons is never handed over, and loses no number either.
    If this is false: inside a branch `@osprey/bounded` leaves out a number the value can really have, and accepts an argument
    outside the bound you wrote; or it keeps numbers that the comparison rules out, and a valid program is refused for a value
    it can never have.
    Given hx: src/osprey/packages/bounded/src/narrow.ospml#tighten (the range the scope holds for the name, or any int)
    Given hy: src/osprey/packages/bounded/src/narrow.ospml#refineSide (the range the checker worked out for the other side)
    Given h: src/osprey/packages/bounded/src/narrow.ospml#truthBinary (it narrows only inside the branch where the comparison held; falsityBinary hands over the negated one, see negated_iff) -/
theorem narrowed_exact {relation aLo aHi bLo bHi x y : Int64}
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) (h : Holds relation x.toInt y.toInt) :
    Inside (narrowedLow relation aLo aHi bLo bHi) (narrowedHigh relation aLo aHi bLo bHi) x ∧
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
  refine ⟨narrowed_inside hx hy h, ?_⟩
  by_cases is : IsRelation relation
  · exact .inr (narrowed_ends is hx hy h)
  · exact .inl is

end bounded.IntervalMathProofs
