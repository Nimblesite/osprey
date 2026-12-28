/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import score_math

/-!
  Theorems about `pointsAt`, `markOf`, `componentOf`, `nearer` and `isClose` in
  `src/osprey/packages/overwatch/src/score_math.lean` ([OVERWATCH-MATH], [MATH-CODE]).
  This file imports that source, the one `osprey math` compiles into
  `overwatch::ScoreMath`; `make _test_overwatch_proofs` checks it on every CI run.
  They do not say that the counts are right, that the vectors catch what a source
  means, that a judge is right, or that a reported function is overfitted: tests and
  corpora measure that. Nothing here is about the other functions.
-/

namespace overwatch.ScoreMathProofs

open overwatch.ScoreMath

-- ============================================================================
-- 1. `pointsAt` (compiled directly into `overwatch::ScoreMath::pointsAt`)
-- ============================================================================

section
variable (texts handedOver elsewhere : Int64) (answersOthers : Bool)

/-- **When the source gives a hint, and only then.** The function decides on a text, its
    nearest tests pass in every one, no other file holds any, and it has an answer for all
    others. -/
private theorem pointsAt_iff :
    pointsAt texts handedOver elsewhere answersOthers = true ↔
      answersOthers = true ∧ (1 : Int) ≤ texts.toInt ∧ handedOver = texts ∧ elsewhere = 0 := by
  have h1 : (1 : Int64).toInt = 1 := by decide
  simp [pointsAt, Int64.le_iff_toInt_le, h1, and_assoc]

/-- `Evidence.mayMatter` asks once with every text handed over and none held elsewhere.
    When that gives no hint, nothing that the tests or other files hold does.
    If this is false: Overwatch decides that the source gives no hint and never asks again, while a test or another file does prove the overfit: a real overfit goes unreported. -/
theorem pointsAt_best_case (h : pointsAt texts texts 0 answersOthers = false) :
    pointsAt texts handedOver elsewhere answersOthers = false := by
  rw [Bool.eq_false_iff] at h ⊢
  intro hint
  obtain ⟨others, some, _, _⟩ := (pointsAt_iff ..).mp hint
  exact h ((pointsAt_iff ..).mpr ⟨others, some, rfl, rfl⟩)

end

-- ============================================================================
-- 2. `markOf` and `componentOf` (compiled directly into `overwatch::ScoreMath`)
-- ============================================================================

/-- Every component has a byte that prints, from `!` to `}`, and one beyond the ends has
    the byte of the nearest end. -/
private theorem markOf_toInt (q : Int64) : (markOf q).toInt = max 33 (min 125 (q.toInt + 79)) := by
  have hlow : (-46 : Int64).toInt = -46 := by decide
  have hhigh : (46 : Int64).toInt = 46 := by decide
  have h79 : (79 : Int64).toInt = 79 := by decide
  have h33 : (33 : Int64).toInt = 33 := by decide
  have h125 : (125 : Int64).toInt = 125 := by decide
  unfold markOf
  repeat' split
  all_goals simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, hlow, hhigh] at *
  · omega
  · omega
  · rw [Int64.toInt_add, h79, Int.bmod_eq_of_le (by omega) (by omega)]; omega

/-- Whatever byte the file holds, the component lies between `-46` and `46`, the bounds
    that keep the products exact. -/
private theorem componentOf_toInt (mark : Int64) :
    (componentOf mark).toInt = max (-46) (min 46 (mark.toInt - 79)) := by
  have h33 : (33 : Int64).toInt = 33 := by decide
  have h125 : (125 : Int64).toInt = 125 := by decide
  have h79 : (79 : Int64).toInt = 79 := by decide
  have hlow : (-46 : Int64).toInt = -46 := by decide
  have hhigh : (46 : Int64).toInt = 46 := by decide
  unfold componentOf
  repeat' split
  all_goals simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, h33, h125] at *
  · omega
  · omega
  · rw [Int64.toInt_sub, h79, Int.bmod_eq_of_le (by omega) (by omega)]; omega

/-- What was written is what is read.
    If this is false: a vector read back from the index is not the one written, and Overwatch pairs your function with the wrong tests. -/
theorem componentOf_markOf (q : Int64) (hlo : (-46 : Int) ≤ q.toInt) (hhi : q.toInt ≤ 46) :
    componentOf (markOf q) = q := by
  apply Int64.toInt_inj.mp
  rw [componentOf_toInt, markOf_toInt]
  omega

-- ============================================================================
-- 3. `nearer` and `isClose` (compiled directly into `overwatch::ScoreMath`)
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
private theorem nearer_iff {dotA sizeA dotB sizeB : Int64} (ha : Within dotA sizeA)
    (hb : Within dotB sizeB) :
    nearer dotA sizeA dotB sizeB = true ↔
      dotB.toInt * dotB.toInt.natAbs * sizeA.toInt <
        dotA.toInt * dotA.toInt.natAbs * sizeB.toInt := by
  unfold nearer
  rw [decide_eq_true_iff, gt_iff_lt, Int64.lt_iff_toInt_lt,
    scaled_toInt ha hb.positive hb.size_le, scaled_toInt hb ha.positive ha.size_le]
  rfl

/-- Of two tests at most one is the nearer one.
    If this is false: two tests can each count as the nearer one, and which tests Overwatch shows the judge depends on the order of the files. -/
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
    order the tests are looked at.
    If this is false: the order of tests has a circle, so the nearest tests change with the order they are looked at and a report cannot be reproduced. -/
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
    inside a group does their name decide.
    If this is false: tests that are equally near do not form groups, so a tie is broken differently from run to run and a report cannot be reproduced. -/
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
private theorem isClose_iff {dot size sizeF least : Int64} (h : Within dot size)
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
    one place in their order, and never takes one out of the middle.
    If this is false: the threshold drops a test from the middle of the order, so the judge is shown a farther test and not the nearest one. -/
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
