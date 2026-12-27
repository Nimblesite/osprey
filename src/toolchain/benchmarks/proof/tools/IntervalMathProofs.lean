import interval_math

/-!
  What the interval rules of `@osprey/bounded` answer, for every `int` ([CORRECT-BY-CONSTRUCTION],
  [MATH-CODE]). This file imports `src/osprey/packages/bounded/src/interval_math.lean`, the one
  that `osprey math` compiles into `bounded::IntervalMath`, so a wrong rule there fails here.
  `make _test_interval_proofs` checks it on every CI run.

  Each range is sound (it holds every answer) and, where it says so, exact (both its ends are
  answers). Trusted: Lean, the generator with the meaning it gives each `Int64` operation
  (`make _test_math_oracle` compares the two), the Osprey compiler, and that the checker hands
  each rule the right ends (`src/osprey/packages/bounded/tests/rules.ospml` tests that).
-/

namespace bounded.IntervalMathProofs

open bounded.IntervalMath

/-- `n` is an `int`. -/
def Fits (n : Int) : Prop := -2 ^ 63 ≤ n ∧ n < 2 ^ 63

/-- `n`, held at the ends of `int`: what `satAdd`, `satSub` and `satMul` answer. -/
def held (n : Int) : Int := max (-2 ^ 63) (min n (2 ^ 63 - 1))

/-- `x` lies in the interval from `lo` to `hi`. -/
def Inside (lo hi x : Int64) : Prop := lo.toInt ≤ x.toInt ∧ x.toInt ≤ hi.toInt

-- ============================================================================
-- Numbers
-- ============================================================================

private theorem fits (a : Int64) : Fits a.toInt := by
  have := a.le_toInt; have := a.toInt_lt
  unfold Fits; omega

private theorem bmod_fits {n : Int} (h : Fits n) : n.bmod (2 ^ 64) = n := by
  unfold Fits at h
  apply Int.bmod_eq_of_le <;> omega

private theorem toInt_add {a b : Int64} (h : Fits (a.toInt + b.toInt)) : (a + b).toInt = a.toInt + b.toInt := by
  rw [Int64.toInt_add, bmod_fits h]

private theorem toInt_sub {a b : Int64} (h : Fits (a.toInt - b.toInt)) : (a - b).toInt = a.toInt - b.toInt := by
  rw [Int64.toInt_sub, bmod_fits h]

private theorem toInt_mul {a b : Int64} (h : Fits (a.toInt * b.toInt)) : (a * b).toInt = a.toInt * b.toInt := by
  rw [Int64.toInt_mul, bmod_fits h]

private theorem min_toInt (a b : Int64) : (min a b).toInt = min a.toInt b.toInt := by
  change (if a ≤ b then a else b).toInt = _
  split <;> rename_i h <;> rw [Int64.le_iff_toInt_le] at h <;> omega

private theorem max_toInt (a b : Int64) : (max a b).toInt = max a.toInt b.toInt := by
  change (if a ≤ b then b else a).toInt = _
  split <;> rename_i h <;> rw [Int64.le_iff_toInt_le] at h <;> omega

private theorem lowest_toInt : (-9223372036854775808 : Int64).toInt = -2 ^ 63 := by decide
private theorem highest_toInt : (9223372036854775807 : Int64).toInt = 2 ^ 63 - 1 := by decide
private theorem zero_toInt : (0 : Int64).toInt = 0 := by decide
private theorem one_toInt : (1 : Int64).toInt = 1 := by decide

private theorem eq_toInt {a b : Int64} : a = b ↔ a.toInt = b.toInt := Int64.toInt_inj.symm

-- ============================================================================
-- Sums, differences and products of two numbers
-- ============================================================================

theorem sumFits_iff (a b : Int64) : sumFits a b = true ↔ Fits (a.toInt + b.toInt) := by
  have ha := fits a; have hb := fits b
  unfold Fits at *
  unfold sumFits
  split <;> rename_i h <;> rw [Int64.lt_iff_toInt_lt, zero_toInt] at h
  · rw [decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, toInt_sub, lowest_toInt]
    · omega
    · rw [lowest_toInt]; unfold Fits; omega
  · rw [decide_eq_true_iff, Int64.le_iff_toInt_le, toInt_sub, highest_toInt]
    · omega
    · rw [highest_toInt]; unfold Fits; omega

theorem differenceFits_iff (a b : Int64) : differenceFits a b = true ↔ Fits (a.toInt - b.toInt) := by
  have ha := fits a; have hb := fits b
  unfold Fits at *
  unfold differenceFits
  split <;> rename_i h <;> rw [Int64.lt_iff_toInt_lt, zero_toInt] at h
  · rw [decide_eq_true_iff, Int64.le_iff_toInt_le, toInt_add, highest_toInt]
    · omega
    · rw [highest_toInt]; unfold Fits; omega
  · rw [decide_eq_true_iff, ge_iff_le, Int64.le_iff_toInt_le, toInt_add, lowest_toInt]
    · omega
    · rw [lowest_toInt]; unfold Fits; omega

/-- A quotient by anything but `-1` is an `int`. -/
private theorem tdiv_fits {n d : Int} (hn : Fits n) (hd : d ≠ -1) : Fits (n.tdiv d) := by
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

private theorem toInt_div {a b : Int64} (h : b.toInt ≠ -1) : (a / b).toInt = a.toInt.tdiv b.toInt := by
  rw [Int64.toInt_div, bmod_fits (tdiv_fits (fits a) h)]

theorem productFits_iff (a b : Int64) : productFits a b = true ↔ Fits (a.toInt * b.toInt) := by
  have ha := fits a; have hb := fits b
  unfold productFits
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

private theorem held_fits {n : Int} (h : Fits n) : held n = n := by unfold held; unfold Fits at h; omega

/-- [`satAdd`] Every held sum lies between the sums of the ends, which are sums themselves. -/
theorem sum_range {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (cappedSum aLo bLo).toInt ≤ held (x.toInt + y.toInt) ∧ held (x.toInt + y.toInt) ≤ (cappedSum aHi bHi).toInt := by
  unfold Inside at *
  rw [cappedSum_held, cappedSum_held]
  exact ⟨held_mono (by omega), held_mono (by omega)⟩

/-- `+` has a range exactly when no sum overflows. -/
theorem sum_known {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    sumKnown aLo aHi bLo bHi = true ↔ ∀ x y, Inside aLo aHi x → Inside bLo bHi y → Fits (x.toInt + y.toInt) := by
  unfold sumKnown
  rw [Bool.and_eq_true, sumFits_iff, sumFits_iff]
  constructor
  · intro ⟨low, high⟩ x y hx hy
    unfold Inside Fits at *; omega
  · intro all
    exact ⟨all _ _ ⟨by omega, ha⟩ ⟨by omega, hb⟩, all _ _ ⟨ha, by omega⟩ ⟨hb, by omega⟩⟩

/-- [`satSub`] Every held difference lies between those of the opposite ends. -/
theorem difference_range {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
    (cappedDifference aLo bHi).toInt ≤ held (x.toInt - y.toInt)
      ∧ held (x.toInt - y.toInt) ≤ (cappedDifference aHi bLo).toInt := by
  unfold Inside at *
  rw [cappedDifference_held, cappedDifference_held]
  exact ⟨held_mono (by omega), held_mono (by omega)⟩

/-- `-` has a range exactly when no difference overflows. -/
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

/-- [`satMul`] Every held product lies in the range. -/
theorem product_range {aLo aHi bLo bHi x y : Int64} (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) :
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

/-- `n` is a held product of a number in each interval. -/
def IsProduct (aLo aHi bLo bHi : Int64) (n : Int) : Prop :=
  ∃ x y, Inside aLo aHi x ∧ Inside bLo bHi y ∧ n = held (x.toInt * y.toInt)

/-- Both ends of the range are products of the two intervals. -/
theorem product_exact {aLo aHi bLo bHi : Int64} (ha : aLo.toInt ≤ aHi.toInt) (hb : bLo.toInt ≤ bHi.toInt) :
    IsProduct aLo aHi bLo bHi (productLow aLo aHi bLo bHi).toInt
      ∧ IsProduct aLo aHi bLo bHi (productHigh aLo aHi bLo bHi).toInt := by
  have a1 : Inside aLo aHi aLo := ⟨by omega, ha⟩
  have a2 : Inside aLo aHi aHi := ⟨ha, by omega⟩
  have b1 : Inside bLo bHi bLo := ⟨by omega, hb⟩
  have b2 : Inside bLo bHi bHi := ⟨hb, by omega⟩
  unfold productLow productHigh
  rw [least_toInt, greatest_toInt]
  exact among ⟨aLo, bLo, a1, b1, cappedProduct_held _ _⟩ ⟨aLo, bHi, a1, b2, cappedProduct_held _ _⟩
    ⟨aHi, bLo, a2, b1, cappedProduct_held _ _⟩ ⟨aHi, bHi, a2, b2, cappedProduct_held _ _⟩

/-- `*` has a range exactly when no product overflows. -/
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

/-- A known range of `+`, `-` or `*` is that of the exact numbers: nothing in it was held back. -/
theorem held_of_known {n : Int} (h : Fits n) : held n = n := held_fits h

-- ============================================================================
-- `covers`
-- ============================================================================

/-- One interval covers another exactly when it holds each of its numbers. -/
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

/-- Every quotient lies in the range. -/
theorem quotient_range {aLo aHi bLo bHi x y : Int64} (known : quotientKnown bLo bHi = true)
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

/-- Both ends of the range are quotients. -/
theorem quotient_exact {aLo aHi bLo bHi : Int64} (known : quotientKnown bLo bHi = true) (ha : aLo.toInt ≤ aHi.toInt) :
    (∃ x y, Inside aLo aHi x ∧ Inside bLo bHi y ∧ (quotientLow aLo bLo bHi).toInt = x.toInt.tdiv y.toInt)
      ∧ ∃ x y, Inside aLo aHi x ∧ Inside bLo bHi y ∧ (quotientHigh aHi bLo bHi).toInt = x.toInt.tdiv y.toInt := by
  have ⟨one, order⟩ := (quotientKnown_iff bLo bHi).1 known
  have b1 : Inside bLo bHi bLo := ⟨by omega, order⟩
  have b2 : Inside bLo bHi bHi := ⟨order, by omega⟩
  unfold quotientLow quotientHigh
  rw [min_toInt, max_toInt, toInt_div (by omega), toInt_div (by omega), toInt_div (by omega), toInt_div (by omega)]
  constructor
  · rcases Int.le_total (aLo.toInt.tdiv bLo.toInt) (aLo.toInt.tdiv bHi.toInt) with h | h
    · exact ⟨aLo, bLo, ⟨by omega, ha⟩, b1, by omega⟩
    · exact ⟨aLo, bHi, ⟨by omega, ha⟩, b2, by omega⟩
  · rcases Int.le_total (aHi.toInt.tdiv bLo.toInt) (aHi.toInt.tdiv bHi.toInt) with h | h
    · exact ⟨aHi, bHi, ⟨ha, by omega⟩, b2, by omega⟩
    · exact ⟨aHi, bLo, ⟨ha, by omega⟩, b1, by omega⟩

/-- Every remainder lies between zero and `remainderHigh`. -/
theorem remainder_range {aLo aHi bLo bHi x y : Int64} (known : remainderKnown aLo bLo bHi = true)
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

/-- Every `bitAnd` lies between zero and `maskHigh`. -/
theorem mask_range {aLo aHi bLo bHi x y : Int64} (known : maskKnown aLo bLo = true)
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

/-- The negated comparison holds exactly when the comparison does not. -/
theorem negated_iff {relation : Int64} (is : IsRelation relation) (x y : Int) :
    IsRelation (negated relation) ∧ (Holds (negated relation) x y ↔ ¬ Holds relation x y) := by
  apply six (P := fun r => IsRelation (negated r) ∧ (Holds (negated r) x y ↔ ¬ Holds r x y)) is <;>
    refine ⟨by unfold IsRelation; decide, ?_⟩ <;> simp [negated, Holds] <;> omega

/-- The flipped comparison says the same of its sides swapped. -/
theorem flipped_iff {relation : Int64} (is : IsRelation relation) (x y : Int) :
    IsRelation (flipped relation) ∧ (Holds (flipped relation) y x ↔ Holds relation x y) := by
  apply six (P := fun r => IsRelation (flipped r) ∧ (Holds (flipped r) y x ↔ Holds r x y)) is <;>
    refine ⟨by unfold IsRelation; decide, ?_⟩ <;> simp [flipped, Holds] <;> omega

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

/-- No number that satisfies the comparison is lost: each side keeps every number that some
    number of the other side allows. -/
theorem narrowed_keeps {relation aLo aHi bLo bHi x y : Int64} (is : IsRelation relation)
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) (h : Holds relation x.toInt y.toInt) :
    Inside (narrowedLow relation aLo aHi bLo bHi) (narrowedHigh relation aLo aHi bLo bHi) x := by
  unfold Inside at *
  rw [low_toInt is, high_toInt is]
  have := fits x; have := fits y; unfold Fits at *
  revert h
  apply six (P := fun r => Holds r x.toInt y.toInt → _ ≤ x.toInt ∧ x.toInt ≤ _) is <;> simp [Holds] <;> omega

/-- And nothing more is kept than that: when the comparison can hold at all, both ends of the
    narrowed interval satisfy it with some number of the other side. -/
theorem narrowed_exact {relation aLo aHi bLo bHi x y : Int64} (is : IsRelation relation)
    (hx : Inside aLo aHi x) (hy : Inside bLo bHi y) (h : Holds relation x.toInt y.toInt) :
    (∃ z, Inside bLo bHi z ∧ Holds relation (narrowedLow relation aLo aHi bLo bHi).toInt z.toInt)
      ∧ ∃ z, Inside bLo bHi z ∧ Holds relation (narrowedHigh relation aLo aHi bLo bHi).toInt z.toInt := by
  -- One end of the other side does, or, for `==`, the number itself.
  have some_ {n : Int64} (e : Holds relation n.toInt bLo.toInt ∨ Holds relation n.toInt bHi.toInt
      ∨ Inside bLo bHi n ∧ Holds relation n.toInt n.toInt) :
      ∃ z, Inside bLo bHi z ∧ Holds relation n.toInt z.toInt := by
    unfold Inside at *
    rcases e with e | e | ⟨i, e⟩
    · exact ⟨bLo, by omega, e⟩
    · exact ⟨bHi, by omega, e⟩
    · exact ⟨n, i, e⟩
  have := fits x; have := fits y
  refine ⟨some_ ?_, some_ ?_⟩ <;> unfold Inside Fits at * <;> simp only [low_toInt is, high_toInt is] <;> revert h <;>
    apply six (P := fun r => Holds r x.toInt y.toInt → Holds r _ _ ∨ Holds r _ _ ∨ _ ∧ Holds r _ _) is <;>
    simp [Holds] <;> omega

end bounded.IntervalMathProofs
