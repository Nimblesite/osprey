/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import deadline_rules
import Int64Facts

/-!
[ERR-DEADLINE] [CANCEL-FINALLY] What a deadline may end. The theorems are about `deadline_rules.lean`, the file the
runtime's C is written from.

Not proved: the generator, the C compiler, and the order in which the runtime takes these steps.
Trusted: Lean.
-/
namespace runtime.DeadlineRulesProofs
open runtime.DeadlineRules
open Int64Facts

private theorem shields_restored (shields : Int64) : shieldsAfterLeave (shieldsAfterEnter shields) = shields :=
  Int64.add_sub_cancel shields 1

/-- Once one more `finally` clause has begun no deadline can end the work, however many were open before. Once that clause
    has ended the count is what it was before, so clauses inside each other close one by one, and a deadline can end the work
    exactly when no other clause is open, the work has a deadline and it has no result yet.
    Given counted: src/toolchain/compiler/runtime/effects_runtime.c#run_innermost_finalizer (it leaves only the clause that it entered, as the compiler's own `finally` in effects/deadline.rs does, and a fiber starts with none open)
    If this is false: a deadline stops a cleanup halfway, so a lock stays held or a file stays open, or work that ran one
    cleanup never ends at its deadline any more. -/
theorem enter_finally_shields (timed committed : Bool) (shields : Int64) (counted : 0 ≤ shields.toInt) :
    (let inside := shieldsAfterEnter shields
     canExpire timed committed inside = false ∧ shieldsAfterLeave inside = shields ∧
       (canExpire timed committed (shieldsAfterLeave inside) = true ↔
         timed = true ∧ committed = false ∧ shields.toInt = 0)) := by
  have one : (1 : Int64).toInt = 1 := by decide
  have range := fits shields
  unfold Fits at range
  have open' : shieldsAfterEnter shields ≠ 0 := by
    intro none
    have number := congrArg Int64.toInt none
    unfold shieldsAfterEnter at number
    rw [zero_toInt] at number
    by_cases room : shields.toInt + 1 < 2 ^ 63
    · rw [toInt_add (by unfold Fits; omega), one] at number; omega
    · rw [Int64.toInt_add, one, show shields.toInt = 2 ^ 63 - 1 by omega] at number
      revert number; decide
  refine ⟨by simp [canExpire, open'], shields_restored shields, ?_⟩
  rw [shields_restored shields]
  simp [canExpire, eq_toInt, zero_toInt, and_assoc]

/-- A deadline ends the work exactly when it can end it at all and the work expired before or its time is past, also though
    the clock is read only when `asksClock` says so. And `asksClock` says so exactly when the clock can still change that.
    If this is false: a fiber that wasn't told the time runs on after its deadline, or is ended before it, or every step of a
    fiber reads the clock. -/
theorem skipping_the_clock_changes_nothing (mayExpire expired past : Bool) :
    ((let read := asksClock mayExpire expired && past
      isOver mayExpire expired read) = true ↔ mayExpire = true ∧ (expired = true ∨ past = true)) ∧
    (asksClock mayExpire expired = true ↔ isOver mayExpire expired true ≠ isOver mayExpire expired false) := by
  cases mayExpire <;> cases expired <;> cases past <;> decide

end runtime.DeadlineRulesProofs
