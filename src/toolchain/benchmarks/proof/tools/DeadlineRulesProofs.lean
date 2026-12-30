/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents who did not write it have signed it
   ([PROOF-GUARD-SIGNED]). A commit on this file names no session, so nobody knows who wrote it. -/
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

/-- A deadline can end the work exactly when the work has a deadline, has no result yet and no `finally` clause is open. A clause that
    begins makes the count of open ones one larger, and its end gives back the count there was, so clauses inside each other close one by
    one. The counts go round at the end of a word, which no fiber reaches: it starts with none, and every open clause takes stack.
    If this is false: a deadline stops a cleanup halfway, so a lock stays held or a file stays open, or work that ran one
    cleanup never ends at its deadline any more. -/
theorem enter_finally_shields (timed committed : Bool) (shields : Int64) :
    (canExpire timed committed shields = true ↔ timed = true ∧ committed = false ∧ shields.toInt = 0) ∧
    (shieldsAfterEnter shields).toInt = (if shields.toInt = 2 ^ 63 - 1 then -2 ^ 63 else shields.toInt + 1) ∧
    shieldsAfterLeave (shieldsAfterEnter shields) = shields := by
  have range := fits shields
  unfold Fits at range
  refine ⟨by simp [canExpire, eq_toInt, zero_toInt, and_assoc], ?_, Int64.add_sub_cancel shields 1⟩
  unfold shieldsAfterEnter
  rw [Int64.toInt_add, show (1 : Int64).toInt = 1 by decide]
  split <;> rename_i last
  · rw [last]; decide
  · exact Int.bmod_eq_of_le (by omega) (by omega)

/-- The claim above leaves no other rule for the end of a clause: every count is the one after some clause began. -/
private theorem enter_finally_shields_only_leave (leave : Int64 → Int64)
    (claim : ∀ (timed committed : Bool) (shields : Int64),
      (canExpire timed committed shields = true ↔ timed = true ∧ committed = false ∧ shields.toInt = 0) ∧
      (shieldsAfterEnter shields).toInt = (if shields.toInt = 2 ^ 63 - 1 then -2 ^ 63 else shields.toInt + 1) ∧
      leave (shieldsAfterEnter shields) = shields) : leave = shieldsAfterLeave := by
  funext shields
  have before := (claim true true (shields - 1)).2.2
  rwa [show shieldsAfterEnter (shields - 1) = shields from Int64.sub_add_cancel shields 1] at before

/-- A deadline ends the work exactly when it can end it at all and the work expired before or its time is past. The clock is read only when
    `asksClock` says so, and that changes nothing: it says so exactly when the work can still expire and hasn't.
    If this is false: a fiber that wasn't told the time runs on after its deadline, or is ended before it, or every step of a
    fiber reads the clock. -/
theorem skipping_the_clock_changes_nothing (mayExpire expired past : Bool) :
    (isOver mayExpire expired past = true ↔ mayExpire = true ∧ (expired = true ∨ past = true)) ∧
    isOver mayExpire expired (asksClock mayExpire expired && past) = isOver mayExpire expired past ∧
    (asksClock mayExpire expired = true ↔ mayExpire = true ∧ expired = false) := by
  cases mayExpire <;> cases expired <;> cases past <;> decide

end runtime.DeadlineRulesProofs
