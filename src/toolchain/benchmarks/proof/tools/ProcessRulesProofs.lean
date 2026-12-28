/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import process_rules
import Int64Facts

/-!
  What a caller can tell from the exit status that the process runtime reports, for every status
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C], [BUILTIN-PROCESS-STATUS]). This file imports
  `src/toolchain/compiler/runtime/process_rules.lean`, the one that the runtime's build writes `process_rules_gen.h` from.

  Not proved: the other rules of that file, the generator, the C compiler, and that the runtime calls the rule with the
  facts its parameters are named for.
  Trusted: Lean.
-/

namespace runtime.ProcessRulesProofs

open runtime.ProcessRules
open Int64Facts

/-- Two processes that signals ended report the same status only when it was the same signal, two that ended by themselves
    only when they chose the same exit code, and neither kind reports a status that the other can report, since no exit
    code is below zero.
    Given one: src/toolchain/compiler/runtime/system_process_posix.h#process_status_code (WTERMSIG of a status for which WIFSIGNALED holds; on Windows the runtime passes 9)
    Given other: src/toolchain/compiler/runtime/system_process_posix.h#process_status_code (the same, for the second process)
    Given code: src/toolchain/compiler/runtime/system_process_posix.h#process_status_code (WEXITSTATUS has 8 bits; on Windows a DWORD is widened)
    If this is false: a program takes a child that was killed for one that chose its exit code, or names the wrong signal
    or exit code. -/
theorem signals_tell_apart (exitCode otherExit codeA codeB signalA signalB signalC fallbackA fallbackB fallbackC : Int64)
    (signaled again : Bool) (one : 0 < signalA.toInt) (other : 0 < signalB.toInt) (code : 0 ≤ exitCode.toInt) :
    (let first := processExitStatus false codeA true signalA fallbackA
     let second := processExitStatus false codeB true signalB fallbackB
     let chosen := processExitStatus true exitCode signaled signalC fallbackC
     (first = second ↔ signalA = signalB) ∧ first ≠ chosen ∧
       (chosen = processExitStatus true otherExit again signalB fallbackB ↔ exitCode = otherExit)) := by
  have ended : ∀ {code signal fallback : Int64}, 0 < signal.toInt →
      (processExitStatus false code true signal fallback).toInt = -signal.toInt := by
    intro code signal fallback positive
    have range := fits signal
    unfold Fits at range
    have holds : signal > 0 := by rw [gt_iff_lt, Int64.lt_iff_toInt_lt, zero_toInt]; exact positive
    simp only [processExitStatus, Bool.false_eq_true, if_false, Bool.true_and, decide_eq_true holds, if_true]
    rw [toInt_sub (by unfold Fits; rw [zero_toInt]; omega), zero_toInt]; omega
  dsimp only
  refine ⟨?_, ?_, ?_⟩
  · rw [eq_toInt, eq_toInt, ended one, ended other]; omega
  · intro same
    have number := congrArg Int64.toInt same
    rw [ended one] at number
    simp only [processExitStatus, if_true] at number
    omega
  · simp only [processExitStatus, if_true]

end runtime.ProcessRulesProofs
