/- [IR-LEAN-LIST-RULES] [BUILTIN-LIST-APPEND] (#619)
   Proves the compiled C of `osp_list_flat_next_cap` (`list_rules_def.h`), the next
   capacity of a flat list: for EVERY 64-bit `cap` it answers `64` for `cap <= 0`,
   `cap * 4` for `0 < cap < 4096`, `cap * 2` for `4096 <= cap < 1073741824`, and
   fail-closed `0` from there on (never overflows `int32_t`).

   clang moves both shifts and both comparisons ahead of the choice between them,
   each with a promise (`nuw nsw`, `samesign`) that some capacities break. The
   proof shows that a broken promise never reaches the answer ([IR-LEAN-POISON]). -/
import EmittedFlatListRules

namespace EmittedFlatListGrowth
open LlvmSubset EmittedFlatListRules

/-- Kept or broken, the promise of either shift leaves something in its register: a word, or poison. -/
private theorem shifts_leave (cap : Int) :
    (∃ twice, Leaves (noWrap .shl true true 64 (.int cap) (.int 1)) twice) ∧
    (∃ fourfold, Leaves (noWrap .shl true true 64 (.int cap) (.int 2)) fourfold) := by
  have either : ∀ (kept : Bool) (word : Int),
      ∃ held, Leaves (if kept then .ok (.int word) else .error .poison) held := by
    intro kept word
    cases kept
    · exact ⟨_, .broken⟩
    · exact ⟨_, .answer _⟩
  exact ⟨either _ _, either _ _⟩

/-- `icmp samesign` against a positive constant: the capacity, or poison when it is negative. -/
private theorem same_sign (cap other : Int) (positive : intLt (asSigned 64 other) 0 = false) :
    sameSign 64 (.int cap) (.int other) =
      if intLt (asSigned 64 cap) 0 then .error .poison else .ok (.int cap) := by
  dsimp only [sameSign]
  rw [positive]
  cases intLt (asSigned 64 cap) 0 <;> rfl

/-- Every answer that is not negative lies in the range the function promises. -/
private theorem in_range (word : Int) (low : 0 ≤ word) (high : word < Int.ofNat (2 ^ 63)) :
    inRange 64 0 (-1) (.int word) = .ok (.int word) := by
  have same : asSigned 64 word = word := wrap_64_kept word (Int.le_trans (by decide) low) high
  have opened : inRange 64 0 (-1) (.int word) =
      if intLe 0 (asSigned 64 word) || intLt (asSigned 64 word) (-1) then .ok (.int word) else .error .poison := rfl
  rw [opened, same, (intLe_iff _ _).mpr low]
  rfl

/-- A capacity below `2^30`, doubled or quadrupled, is far from the end of its word. -/
private theorem product_fits (cap factor : Int) (positive : 0 < asSigned 64 cap) (small : asSigned 64 cap < 1073741824)
    (pos : 0 < factor) (few : factor ≤ 4) :
    0 ≤ asSigned 64 cap * factor ∧ asSigned 64 cap * factor < Int.ofNat (2 ^ 63) := by
  refine ⟨Int.mul_nonneg (Int.le_of_lt positive) (Int.le_of_lt pos), ?_⟩
  have step : asSigned 64 cap * factor ≤ asSigned 64 cap * 4 := Int.mul_le_mul_of_nonneg_left few (Int.le_of_lt positive)
  have top : asSigned 64 cap * 4 < 1073741824 * 4 := Int.mul_lt_mul_of_pos_right small (by decide)
  exact Int.lt_of_le_of_lt step (Int.lt_trans top (by decide))

/-- So it keeps both promises: neither shift wraps, read signed or unsigned. -/
private theorem shift_exact (cap : Int) (positive : 0 < asSigned 64 cap)
    (small : asSigned 64 cap < 1073741824) :
    noWrap .shl true true 64 (.int cap) (.int 1) = .ok (.int (asSigned 64 cap * 2)) ∧
    noWrap .shl true true 64 (.int cap) (.int 2) = .ok (.int (asSigned 64 cap * 4)) := by
  have same := unsigned_of_signed cap (Int.le_of_lt positive)
  have opened : ∀ factor : Int, 0 < factor → factor ≤ 4 →
      (if (inSignedHalf (2 ^ 63) (asSigned 64 cap * factor)) &&
          (intLe 0 (unsigned 64 cap * factor) && intLt (unsigned 64 cap * factor) (Int.ofNat (2 ^ 64)))
        then (Except.ok (.int (wrap 64 (asSigned 64 cap * factor))) : Except Fault Val)
        else .error .poison) = .ok (.int (asSigned 64 cap * factor)) := by
    intro factor pos few
    obtain ⟨low, high⟩ := product_fits cap factor positive small pos few
    have low' : Int.negOfNat (2 ^ 63) ≤ asSigned 64 cap * factor := Int.le_trans (by decide) low
    have high' : asSigned 64 cap * factor < Int.ofNat (2 ^ 64) := Int.lt_trans high (by decide)
    rw [same, inSignedHalf, (intLe_iff _ _).mpr low', (intLt_iff _ _).mpr high,
      (intLe_iff _ _).mpr low, (intLt_iff _ _).mpr high', wrap_64_kept _ low' high]
    rfl
  constructor
  · refine Eq.trans ?_ (opened 2 (by decide) (by decide)); kernel_rfl
  · refine Eq.trans ?_ (opened 4 (by decide) (by decide)); kernel_rfl

/-- The compiled code computes both comparisons and both shifts first and selects after,
    so a shift that broke its promise must be one that is not selected. -/
private theorem chosen_leaves (cap : Int) (twice fourfold : Val) (notNegative : intLt (asSigned 64 cap) 0 = false)
    (doubled : Leaves (noWrap .shl true true 64 (.int cap) (.int 1)) twice)
    (quadrupled : Leaves (noWrap .shl true true 64 (.int cap) (.int 2)) fourfold) :
    Leaves
      (inRange 64 0 (-1) (if intLt (asSigned 64 cap) (asSigned 64 1) then .int 64
        else if intLt (unsigned 64 cap) (unsigned 64 4096) then fourfold
        else if intLt (unsigned 64 cap) (unsigned 64 1073741824) then twice else .int 0))
      (.int (if intLt (asSigned 64 cap) 1 then 64
        else if intLt (asSigned 64 cap) 4096 then asSigned 64 cap * 4
        else if intLt (asSigned 64 cap) 1073741824 then asSigned 64 cap * 2 else 0)) := by
  have some' : 0 ≤ asSigned 64 cap := by
    refine Int.not_lt.mp fun low => ?_
    rw [(intLt_iff _ _).mpr low] at notNegative
    cases notNegative
  rw [unsigned_of_signed cap some', show asSigned 64 1 = 1 from rfl, show unsigned 64 4096 = 4096 from rfl,
    show unsigned 64 1073741824 = 1073741824 from rfl]
  cases least : intLt (asSigned 64 cap) 1 with
  | true => exact .answer _
  | false =>
    have positive : 0 < asSigned 64 cap := by
      refine Int.not_le.mp fun low => ?_
      rw [(intLt_iff _ _).mpr (Int.lt_of_le_of_lt low (by decide))] at least
      cases least
    cases below : intLt (asSigned 64 cap) 1073741824 with
    | true =>
      have small := (intLt_iff _ _).mp below
      have exact' := shift_exact cap positive small
      rw [exact'.1] at doubled
      rw [exact'.2] at quadrupled
      rw [doubled.unique, quadrupled.unique]
      cases intLt (asSigned 64 cap) 4096
      · obtain ⟨low, high⟩ := product_fits cap 2 positive small (by decide) (by decide)
        exact .of_eq (in_range _ low high)
      · obtain ⟨low, high⟩ := product_fits cap 4 positive small (by decide) (by decide)
        exact .of_eq (in_range _ low high)
    | false =>
      have big : intLt (asSigned 64 cap) 4096 = false := by
        cases less : intLt (asSigned 64 cap) 4096 with
        | false => rfl
        | true =>
          rw [(intLt_iff _ _).mpr (Int.lt_trans ((intLt_iff _ _).mp less) (by decide))] at below
          cases below
      rw [big]
      exact .answer _

/-- Exact characterization of `osp_list_flat_next_cap` for EVERY 64-bit `cap`
    (#619): four times the capacity while it is small, then twice, and `0` once
    doubling could pass `INT32_MAX`. Neither product ever wraps. -/
theorem flat_next_cap_exact (cap : Int) :
    run EmittedListRt.«osp_list_flat_next_cap» [.int cap]
      = .ok (.int (if intLt (asSigned 64 cap) 1 then 64
                   else if intLt (asSigned 64 cap) 4096 then asSigned 64 cap * 4
                   else if intLt (asSigned 64 cap) 1073741824 then asSigned 64 cap * 2
                   else 0)) := by
  obtain ⟨⟨twice, doubled⟩, fourfold, quadrupled⟩ := shifts_leave cap
  have s1 := same_sign cap 1073741824 rfl
  have s2 := same_sign cap 4096 rfl
  cases negative : intLt (asSigned 64 cap) 0 with
  | true =>
    have below : intLt (asSigned 64 cap) 1 = true :=
      (intLt_iff _ _).mpr (Int.lt_trans ((intLt_iff _ _).mp negative) (by decide))
    have chosen : Leaves (inRange 64 0 (-1) (if intLt (asSigned 64 cap) (asSigned 64 1) then .int 64 else .poison))
        (.int 64) := by
      rw [show asSigned 64 1 = 1 from rfl, below]; exact .answer _
    rw [below]
    rw [negative] at s1 s2
    have broken : ∀ {r : Except Fault Val}, r = .error .poison → Leaves r .poison := fun same => same ▸ .broken
    run_leaf [broken s1, doubled, broken s2, quadrupled, chosen]
  | false =>
    rw [negative] at s1 s2
    have chosen : Leaves
        (inRange 64 0 (-1) (if intLt (asSigned 64 cap) (asSigned 64 1) then .int 64
          else if intLt (unsigned 64 cap) (unsigned 64 4096) then fourfold
          else if intLt (unsigned 64 cap) (unsigned 64 1073741824) then twice else .int 0))
        (.int (if intLt (asSigned 64 cap) 1 then 64
          else if intLt (asSigned 64 cap) 4096 then asSigned 64 cap * 4
          else if intLt (asSigned 64 cap) 1073741824 then asSigned 64 cap * 2 else 0)) :=
      chosen_leaves cap twice fourfold negative doubled quadrupled
    run_leaf [s1, doubled, s2, quadrupled, chosen]

/-- For EVERY non-positive `cap`, `osp_list_flat_next_cap` returns `64`. -/
theorem flat_next_cap_nonpos (cap : Int) (h : intLt (asSigned 64 cap) 1 = true) :
    run EmittedListRt.«osp_list_flat_next_cap» [.int cap] = .ok (.int 64) := by
  rw [flat_next_cap_exact, h]
  rfl

/-- For EVERY positive `cap >= 1073741824` (`cap * 2 > INT32_MAX`),
    `osp_list_flat_next_cap` returns fail-closed `0` (never wraps `int32_t`). -/
theorem flat_next_cap_overflow_zero (cap : Int)
    (hpos : intLt (asSigned 64 cap) 1 = false)
    (hbig1 : intLt (asSigned 64 cap) 4096 = false)
    (hbig2 : intLt (asSigned 64 cap) 1073741824 = false) :
    run EmittedListRt.«osp_list_flat_next_cap» [.int cap] = .ok (.int 0) := by
  rw [flat_next_cap_exact, hpos, hbig1, hbig2]
  rfl
/-- Concrete growth-schedule and overflow-boundary witnesses. -/
theorem flat_next_cap_schedule :
    run EmittedListRt.«osp_list_flat_next_cap» [.int 0] = .ok (.int 64) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int (-5)] = .ok (.int 64) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 64] = .ok (.int 256) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 256] = .ok (.int 1024) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 1024] = .ok (.int 4096) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 4096] = .ok (.int 8192) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 1073741823] = .ok (.int 2147483646) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 1073741824] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_flat_next_cap» [.int 9223372036854775807] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩ <;> kernel_rfl

end EmittedFlatListGrowth
