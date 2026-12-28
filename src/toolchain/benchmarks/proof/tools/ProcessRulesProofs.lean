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

  Not proved: the rules of that file that no theorem here names, the generator, the C compiler, and that the runtime calls the rule with the
  facts its parameters are named for.
  Trusted: Lean.
-/

namespace runtime.ProcessRulesProofs

open runtime.ProcessRules
open Int64Facts

/-- Two processes that signals ended report the same status only when it was the same signal, two that ended by themselves
    only when they chose the same exit code, and neither kind reports a status that the other can report, since no exit
    code is below zero. `runArgv` tells the same story of the same ending. Its `runStatus` is the exit code for a run
    that ended by itself, -2 exactly for one that a signal ended and -1 exactly for a dead handle, so no exit code is taken for either. Its `runSignal` is the
    signal of a run, 0 for none, and -1 exactly for a dead handle or a number that is no signal. A signal number counts only for a process that a signal
    ended: without one the answer is as if there were no number.
    Given one: src/toolchain/compiler/runtime/system_process_posix.h#process_status_code (WTERMSIG of a status for which WIFSIGNALED holds; on Windows the runtime passes 9)
    Given other: src/toolchain/compiler/runtime/system_process_posix.h#process_status_code (the same, for the second process)
    Given code: src/toolchain/compiler/runtime/system_process_posix.h#process_status_code (WEXITSTATUS has 8 bits; on Windows a DWORD is widened)
    Given captured: src/toolchain/compiler/runtime/process_capture_posix.h#capture_run (it answers a failure unless the program exited, with a WEXITSTATUS of 8 bits, or a signal ended it; on Windows process_capture_win.h#capture_collect widens a DWORD or answers a failure)
    If this is false: a program takes a child that was killed for one that chose its exit code, or names the wrong signal
    or exit code. -/
theorem signals_tell_apart (exitCode status codeA codeB signalA signalB signalC fallbackA fallbackB fallbackC : Int64)
    (signaled live : Bool) (one : 0 < signalA.toInt) (other : 0 < signalB.toInt) (code : 0 ≤ exitCode.toInt)
    (captured : 0 < signalC.toInt ∨ 0 ≤ status.toInt) :
    (let first := processExitStatus false codeA true signalA fallbackA
     let second := processExitStatus false codeB true signalB fallbackB
     let chosen := processExitStatus true exitCode signaled signalC fallbackC
     (first = second ↔ signalA = signalB) ∧ first ≠ chosen ∧
       chosen = exitCode ∧ first.toInt = -signalA.toInt ∧
       processExitStatus false codeA false signalA fallbackA = fallbackA ∧
       processExitStatus false codeB true 0 fallbackA = fallbackA) ∧
    (captureStatusOutcome live status signalC = -1 ↔ live = false) ∧
    (captureStatusOutcome live status signalC = -2 ↔ live = true ∧ 0 < signalC.toInt) ∧
    (0 ≤ (captureStatusOutcome live status signalC).toInt ↔ live = true ∧ signalC.toInt ≤ 0) ∧
    (live = false ∨ 0 < signalC.toInt ∨ captureStatusOutcome live status signalC = status) ∧
    (captureSignalOutcome live signalC = -1 ↔ live = false ∨ signalC.toInt < 0) ∧
    (captureSignalOutcome live signalC = signalC ↔ signalC = -1 ∨ (live = true ∧ 0 ≤ signalC.toInt)) := by
  have ended : ∀ {code signal fallback : Int64}, 0 < signal.toInt →
      (processExitStatus false code true signal fallback).toInt = -signal.toInt := by
    intro code signal fallback positive
    have range := fits signal
    unfold Fits at range
    have holds : signal > 0 := by rw [gt_iff_lt, Int64.lt_iff_toInt_lt, zero_toInt]; exact positive
    simp only [processExitStatus, Bool.false_eq_true, if_false, Bool.true_and, decide_eq_true holds, if_true]
    rw [toInt_sub (by unfold Fits; rw [zero_toInt]; omega), zero_toInt]; omega
  have minus : (-1 : Int64).toInt = -1 := by decide
  have killed : (-2 : Int64).toInt = -2 := by decide
  refine ⟨?_, ?_⟩
  · dsimp only
    refine ⟨?_, ?_, rfl, ended one, rfl, rfl⟩
    · rw [eq_toInt, eq_toInt, ended one, ended other]; omega
    · intro same
      have number := congrArg Int64.toInt same
      rw [ended one] at number
      simp only [processExitStatus, if_true] at number
      omega
  · unfold captureStatusOutcome captureSignalOutcome
    simp only [eq_toInt, minus, killed]
    cases live
    · simp [minus]; omega
    · have positive : signalC > 0 ↔ 0 < signalC.toInt := by rw [gt_iff_lt, Int64.lt_iff_toInt_lt, zero_toInt]
      have real : signalC ≥ 0 ↔ 0 ≤ signalC.toInt := by rw [ge_iff_le, Int64.le_iff_toInt_le, zero_toInt]
      simp only [positive, real, Bool.not_true, Bool.true_and, decide_eq_true_eq]
      by_cases ends : 0 < signalC.toInt <;> by_cases some : 0 ≤ signalC.toInt <;> simp [ends, some, minus, killed] <;> omega

end runtime.ProcessRulesProofs
