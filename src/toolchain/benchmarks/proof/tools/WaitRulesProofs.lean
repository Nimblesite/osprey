/- A theorem here counts once MutantKit passes it and two agents who did not write it have signed it
   ([PROOF-GUARD-SIGNED]). A theorem that does not count yet says so in its own comment ([PROOF-GUARD-KIND]). -/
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

/-- What is left at `now` until any cutoff, in exact numbers: zero when the clock failed or the cutoff has passed,
    and otherwise the exact difference `cutoff - now`.
    If this is false: a timed wait reports negative or wrapped remaining time, letting expired waits hang or cutting
    live waits short. -/
theorem left_value (now cutoff : Int64) : (msLeft now cutoff).toInt =
    if now.toInt < 0 then 0 else max 0 (cutoff.toInt - now.toInt) := by
  have := fits now; have := fits cutoff
  unfold Fits at *
  unfold msLeft
  by_cases over : now.toInt < 0 ∨ cutoff.toInt ≤ now.toInt
  · simp [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, over]; omega
  · simp only [Int64.lt_iff_toInt_lt, Int64.le_iff_toInt_le, zero_toInt, over, Bool.or_eq_true, decide_eq_true_iff,
      if_false, ge_iff_le]
    rw [toInt_sub (by unfold Fits; omega)]; omega

/-- A wait that began at `started` ends once its budget is over, whichever two moments the clock gave: a budget below zero
    is none, an end past the last moment a clock can show is that moment, and a clock that failed at either moment leaves
    nothing.
    If this is false: a deadline ends work before its time, lets it run on after it, or never ends it because the sum of
    a late clock and a long budget wrapped around. -/
theorem wait_ends_with_its_budget (started now budget : Int64) :
    (let cutoff := cutoffMs started budget
     (msLeft now cutoff).toInt) =
      if started.toInt < 0 ∨ now.toInt < 0 then 0
      else max 0 (min (started.toInt + max 0 budget.toInt) (2 ^ 63 - 1) - now.toInt) := by
  have := fits started
  unfold Fits at *
  dsimp only
  rw [left_value, cutoff_never_wraps]
  split <;> split <;> (try split) <;> omega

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

/-- A sleeper with a deadline wakes at the moment it asked for or at its deadline, whichever comes first, and does not
    sleep at all once the deadline has passed or the clock failed. One without a deadline, which is what a number below
    zero for `limit` says, sleeps for as long as it asked.
    If this is false: a sleeping fiber overruns its deadline and its caller waits on, it wakes before both, or a sleep
    outside every deadline is cut short. -/
theorem sleeper_wakes_in_time (wanted now cutoff limit : Int64) :
    (let left := msLeft now cutoff
     now.toInt + (sleepMs wanted left).toInt) =
      (if now.toInt < 0 then now.toInt
       else min (now.toInt + max 0 wanted.toInt) (max now.toInt cutoff.toInt)) ∧
    (sleepMs wanted limit).toInt =
      (if limit.toInt < 0 then max 0 wanted.toInt else min (max 0 wanted.toInt) limit.toInt) := by
  have left := left_value now cutoff
  dsimp only
  generalize msLeft now cutoff = rest at left
  have value (rest : Int64) : (sleepMs wanted rest).toInt =
      if wanted.toInt ≤ 0 then 0 else if 0 ≤ rest.toInt ∧ rest.toInt < wanted.toInt then rest.toInt else wanted.toInt := by
    unfold sleepMs
    simp only [Int64.le_iff_toInt_le, Int64.lt_iff_toInt_lt, ge_iff_le, gt_iff_lt, zero_toInt, Bool.and_eq_true, decide_eq_true_iff]
    split
    · exact zero_toInt
    · split <;> rfl
  rw [value, value]
  constructor
  · split at left <;> split <;> (try split) <;> omega
  · split <;> (try split) <;> (try split) <;> omega

end runtime.WaitRulesProofs
