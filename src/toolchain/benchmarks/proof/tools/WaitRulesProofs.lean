/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import wait_rules
import Int64Facts

/-!
  A timed wait ends when it was promised to end ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C], [ERR-MODEL-GAPS-CLOCK]).
  The theorems are about `wait_rules.lean`, the file the runtime's C is written from.
  Not proved: the generator, the C compiler, and that the clock never goes back.
  Trusted: Lean.
-/

namespace runtime.WaitRulesProofs

open runtime.WaitRules
open Int64Facts

/-- A wait's cutoff stays at `now` when the clock failed or the budget is non-positive, and otherwise lands at
    `now + budget` clamped to the largest clock value (`2^63 - 1`) without wrapping around.
    If this is false: adding a budget to a late clock overflows into a negative timestamp and expires a live wait
    immediately, or ends the wait at the wrong millisecond. -/
theorem cutoff_never_wraps (now budget : Int64) :
    (cutoffMs now budget).toInt =
      if now.toInt < 0 ∨ budget.toInt ≤ 0 then now.toInt
      else min (now.toInt + budget.toInt) (2 ^ 63 - 1) := by
  have := fits now; have := fits budget
  unfold Fits at *
  unfold cutoffMs
  by_cases none : now.toInt < 0 ∨ budget.toInt ≤ 0
  · simp [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, none]
  · have room : (9223372036854775807 - budget).toInt = 2 ^ 63 - 1 - budget.toInt := by
      rw [toInt_sub (by unfold Fits; rw [highest_toInt]; omega), highest_toInt]
    simp only [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, none, Bool.or_eq_true, decide_eq_true_iff,
      if_false, gt_iff_lt, room]
    split
    · rw [highest_toInt]; omega
    · rw [toInt_add (by unfold Fits; omega)]; omega

/-- A wait that began at `started` with a budget still has time at `now` for exactly as long as the budget lasts,
    and nothing once the clock failed, the budget is non-positive, or the budget's cutoff (clamped to the last moment
    a clock can show) has passed.
    Given began: src/toolchain/compiler/runtime/fiber_deadline.h#fiber_cutoff_remaining_ms (the same clock, read later)
    If this is false: a deadline ends work before its time, lets it run on after it, or never ends it because the sum of
    a late clock and a long budget wrapped around. -/
theorem wait_ends_with_its_budget (started now budget : Int64) (began : started.toInt ≤ now.toInt) :
    (let cutoff := cutoffMs started budget
     (msLeft now cutoff).toInt) =
      if started.toInt < 0 ∨ budget.toInt ≤ 0 then 0
      else max 0 (min (started.toInt + budget.toInt) (2 ^ 63 - 1) - now.toInt) := by
  have left_value : (msLeft now (cutoffMs started budget)).toInt =
      if now.toInt < 0 ∨ (cutoffMs started budget).toInt ≤ now.toInt then 0
      else (cutoffMs started budget).toInt - now.toInt := by
    have := fits now; have := fits (cutoffMs started budget)
    unfold Fits at *
    unfold msLeft
    by_cases over : now.toInt < 0 ∨ (cutoffMs started budget).toInt ≤ now.toInt
    · simp [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, over]
    · simp only [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, over, Bool.or_eq_true, decide_eq_true_iff,
        if_false, ge_iff_le]
      exact toInt_sub (by unfold Fits; omega)
  dsimp only
  rw [left_value, cutoff_never_wraps]
  split <;> split at * <;> omega

/-- Nothing is left to wait for if and only if there was no budget, the clock failed when the wait began or fails now,
    or the budget's cutoff (clamped to the last moment a clock can show) has already been reached.
    Given began: src/toolchain/compiler/runtime/fiber_deadline.h#fiber_cutoff_remaining_ms (the same clock, read later)
    If this is false: a fiber whose clock broke or whose budget ran out waits for ever, or a fiber with remaining budget
    wakes up as if its deadline had already passed. -/
theorem no_budget_or_clock_waits_for_nothing (started now budget : Int64)
    (began : started.toInt ≤ now.toInt ∨ now.toInt < 0) :
    (let cutoff := cutoffMs started budget
     (msLeft now cutoff).toInt = 0) ↔
      started.toInt < 0 ∨ budget.toInt ≤ 0 ∨ now.toInt < 0 ∨
        min (started.toInt + budget.toInt) (2 ^ 63 - 1) ≤ now.toInt := by
  have left_value : (msLeft now (cutoffMs started budget)).toInt =
      if now.toInt < 0 ∨ (cutoffMs started budget).toInt ≤ now.toInt then 0
      else (cutoffMs started budget).toInt - now.toInt := by
    have := fits now; have := fits (cutoffMs started budget)
    unfold Fits at *
    unfold msLeft
    by_cases over : now.toInt < 0 ∨ (cutoffMs started budget).toInt ≤ now.toInt
    · simp [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, over]
    · simp only [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, over, Bool.or_eq_true, decide_eq_true_iff,
        if_false, ge_iff_le]
      exact toInt_sub (by unfold Fits; omega)
  dsimp only
  rw [left_value, cutoff_never_wraps]
  split <;> split at * <;> omega

/-- What is left for a response is zero when the clock failed, went backwards, or has no positive limit, and otherwise
    the exact time remaining until `started + limit` (clamped to the last moment a clock can show).
    If this is false: a slow client holds a server's thread longer than the limit, a response is cut off before its time,
    or a client gets a wait that does not fit the `int` that `poll` takes. -/
theorem response_gets_its_limit (started now limit : Int64) :
    (windowLeft started now limit).toInt =
      if started.toInt ≤ 0 ∨ now.toInt < started.toInt ∨ limit.toInt ≤ 0 then 0
      else max 0 (min (started.toInt + limit.toInt) (2 ^ 63 - 1) - now.toInt) := by
  have value : (windowLeft started now limit).toInt =
      if started.toInt ≤ 0 ∨ now.toInt < started.toInt then 0 else (msLeft now (cutoffMs started limit)).toInt := by
    unfold windowLeft
    by_cases none : started.toInt ≤ 0 ∨ now.toInt < started.toInt <;>
      simp [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, none]
  have left_value : (msLeft now (cutoffMs started limit)).toInt =
      if now.toInt < 0 ∨ (cutoffMs started limit).toInt ≤ now.toInt then 0
      else (cutoffMs started limit).toInt - now.toInt := by
    have := fits now; have := fits (cutoffMs started limit)
    unfold Fits at *
    unfold msLeft
    by_cases over : now.toInt < 0 ∨ (cutoffMs started limit).toInt ≤ now.toInt
    · simp [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, over]
    · simp only [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, over, Bool.or_eq_true, decide_eq_true_iff,
        if_false, ge_iff_le]
      exact toInt_sub (by unfold Fits; omega)
  rw [value, left_value, cutoff_never_wraps]
  split <;> (try split) <;> (try split at *) <;> omega

/-- A sleep lasts as long as it was asked to (clamped below at zero), unless a non-negative deadline comes first:
    then it lasts exactly until the deadline.
    If this is false: a sleeping fiber overruns its deadline, wakes too early, or hands the operating system a time below
    zero, which some read as for ever. -/
theorem sleep_ends_by_the_deadline (wanted left : Int64) :
    (sleepMs wanted left).toInt =
      if 0 ≤ left.toInt then min (max 0 wanted.toInt) left.toInt else max 0 wanted.toInt := by
  have value : (sleepMs wanted left).toInt =
      if wanted.toInt ≤ 0 then 0 else if 0 ≤ left.toInt ∧ left.toInt < wanted.toInt then left.toInt else wanted.toInt := by
    unfold sleepMs
    simp only [Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt, ge_iff_le, gt_iff_lt, zero_toInt, Bool.and_eq_true, decide_eq_true_iff]
    split
    · exact zero_toInt
    · split <;> rfl
  rw [value]
  split <;> (try split) <;> omega

end runtime.WaitRulesProofs
