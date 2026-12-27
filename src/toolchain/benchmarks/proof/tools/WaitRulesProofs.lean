/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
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

private theorem cutoff_value (now budget : Int64) :
    (cutoffMs now budget).toInt =
      if now.toInt < 0 ∨ budget.toInt ≤ 0 then now.toInt else min (now.toInt + budget.toInt) (2 ^ 63 - 1) := by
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

private theorem left_value (now cutoff : Int64) :
    (msLeft now cutoff).toInt = if now.toInt < 0 ∨ cutoff.toInt ≤ now.toInt then 0 else cutoff.toInt - now.toInt := by
  have := fits now; have := fits cutoff
  unfold Fits at *
  unfold msLeft
  by_cases over : now.toInt < 0 ∨ cutoff.toInt ≤ now.toInt
  · simp [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, over]
  · simp only [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, over, Bool.or_eq_true, decide_eq_true_iff,
      if_false, ge_iff_le]
    exact toInt_sub (by unfold Fits; omega)

/-- A wait that began at `started` with a budget still has time at `now` exactly while the budget lasts, and what it is
    told is left ends it on the millisecond the budget ends. Only the last moment a clock can show ends it sooner.
    Given began: src/toolchain/compiler/runtime/fiber_deadline.h#fiber_cutoff_remaining_ms (the same clock, read later)
    If this is false: a deadline ends work before its time, lets it run on after it, or never ends it because the sum of
    a late clock and a long budget wrapped around. -/
theorem wait_ends_with_its_budget (started now budget : Int64) (began : started.toInt ≤ now.toInt) :
    started.toInt < 0 ∨ budget.toInt ≤ 0 ∨
      (0 < (msLeft now (cutoffMs started budget)).toInt ↔ now.toInt < min (started.toInt + budget.toInt) (2 ^ 63 - 1)) ∧
      (0 < (msLeft now (cutoffMs started budget)).toInt →
        now.toInt + (msLeft now (cutoffMs started budget)).toInt = min (started.toInt + budget.toInt) (2 ^ 63 - 1)) := by
  rw [left_value, cutoff_value]
  by_cases none : started.toInt < 0 ∨ budget.toInt ≤ 0
  · omega
  · right; right; rw [if_neg none]; split <;> omega

/-- Without a budget, or with a clock that failed when the wait began or fails now, nothing is left to wait for.
    Given began: src/toolchain/compiler/runtime/fiber_deadline.h#fiber_cutoff_remaining_ms (the same clock, read later)
    If this is false: a fiber whose clock broke, or whose budget is zero, waits for ever. -/
theorem no_budget_or_clock_waits_for_nothing (started now budget : Int64)
    (began : started.toInt ≤ now.toInt ∨ now.toInt < 0) (none : started.toInt < 0 ∨ budget.toInt ≤ 0 ∨ now.toInt < 0) :
    (msLeft now (cutoffMs started budget)).toInt = 0 := by
  rw [left_value, cutoff_value]
  split <;> split at * <;> omega

/-- What is left for a response is never below zero or above its limit, there is something left exactly while the clock
    works and fewer than `limit` milliseconds went by, and then it is all that did not go by.
    If this is false: a slow client holds a server's thread longer than the limit, a response is cut off before its time,
    or a client gets a wait that does not fit the `int` that `poll` takes. -/
theorem response_gets_its_limit (started now limit : Int64) :
    limit.toInt < 0 ∨ 2 ^ 63 - 1 - limit.toInt < started.toInt ∨
      (0 ≤ (windowLeft started now limit).toInt ∧ (windowLeft started now limit).toInt ≤ limit.toInt) ∧
      (0 < (windowLeft started now limit).toInt ↔
        0 < started.toInt ∧ started.toInt ≤ now.toInt ∧ now.toInt - started.toInt < limit.toInt) ∧
      (0 < (windowLeft started now limit).toInt →
        now.toInt - started.toInt + (windowLeft started now limit).toInt = limit.toInt) := by
  have value : (windowLeft started now limit).toInt =
      if started.toInt ≤ 0 ∨ now.toInt < started.toInt then 0 else (msLeft now (cutoffMs started limit)).toInt := by
    unfold windowLeft
    by_cases none : started.toInt ≤ 0 ∨ now.toInt < started.toInt <;>
      simp [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, none]
  rw [value, left_value, cutoff_value]
  split <;> (try split) <;> (try split at *) <;> omega

/-- A sleep lasts as long as it was asked to, unless a deadline comes first: then it lasts exactly until the deadline.
    If this is false: a sleeping fiber overruns its deadline, wakes too early, or hands the operating system a time below
    zero, which some read as for ever. -/
theorem sleep_ends_by_the_deadline (wanted left : Int64) :
    0 ≤ (sleepMs wanted left).toInt ∧ (0 ≤ left.toInt → (sleepMs wanted left).toInt ≤ left.toInt) ∧
      (0 ≤ wanted.toInt → (sleepMs wanted left).toInt = wanted.toInt ∨
        0 ≤ left.toInt ∧ left.toInt < wanted.toInt ∧ (sleepMs wanted left).toInt = left.toInt) := by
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
