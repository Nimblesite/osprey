import process_rules
import Int64Facts

/-!
  What the process runtime's pure decisions answer, for every input
  ([CORRECT-BY-CONSTRUCTION], [MATH-CODE-C]). This file imports
  `src/toolchain/compiler/runtime/process_rules.lean`, the one that the runtime's build writes
  `process_rules_gen.h` from, so a wrong rule there fails here.
  `make _test_process_rules_proofs` checks it.

  Not proved here:
  - the generator. The C is written from these definitions by `osprey-lean`, which is not proved;
  - the C compiler, and that C's `int64_t` and `bool` behave as Lean's `Int64` and `Bool`;
  - that the runtime calls each rule with the facts its parameters are named for, or does
    what the rule allows and nothing more.
  Trusted: Lean.
-/

namespace runtime.ProcessRulesProofs

open runtime.ProcessRules
open Int64Facts

private theorem two : (2 : Int64).toInt = 2 := by decide

/-- `killProcess` never reports success for a dead handle, and reports a refusal only for
    a running tree that the platform refused to end. -/
theorem kill_outcome_exact (live running refused : Bool) :
    processKillOutcome live running refused =
      if live then (if running && refused then -2 else 0) else -1 := by
  cases live <;> cases running <;> cases refused <;> rfl

theorem kill_dead_handle_fails (running refused : Bool) :
    processKillOutcome false running refused = -1 := by
  cases running <;> cases refused <;> rfl

/-- A record is never freed while a use remains or before it left the table. -/
theorem record_freed_iff (usersLeft : Int64) (released : Bool) :
    processRecordFreed usersLeft released = true ↔ released = true ∧ usersLeft = 0 := by
  simp [processRecordFreed]

/-- A connected watchdog whose peer is alive is never replaced. -/
theorem guard_replace_iff (connected peerGone : Bool) :
    guardReplace connected peerGone = true ↔ connected = false ∨ peerGone = true := by
  cases connected <;> cases peerGone <;> decide

/-- A group is added to the watchdog's table only below its capacity. -/
theorem guard_room_iff (count capacity : Int64) :
    guardHasRoom count capacity = true ↔ count.toInt < capacity.toInt := by
  simp [guardHasRoom, Int64.lt_iff_toInt_lt]

/-- A normal exit reports its code. -/
theorem exit_status_exited (exitCode : Int64) (signaled : Bool) (termSignal fallback : Int64) :
    processExitStatus true exitCode signaled termSignal fallback = exitCode := rfl

/-- A normal exit reports its code, death by a positive signal N reports exact `-N` without wrapping
    (strictly below zero, never colliding with a non-negative exit code), and otherwise the fallback is kept.
    If this is false: a process killed by a signal reports a wrapped or wrong status, or is mistaken for a
    normal exit code. -/
theorem exit_status_signal (exited : Bool) (exitCode : Int64) (signaled : Bool) (termSignal fallback : Int64) :
    (processExitStatus exited exitCode signaled termSignal fallback).toInt =
      if exited then exitCode.toInt
      else if signaled && 0 < termSignal.toInt then -termSignal.toInt
      else fallback.toInt := by
  have range := fits termSignal
  unfold Fits at range
  unfold processExitStatus
  cases exited with
  | true => simp
  | false =>
    cases signaled with
    | false => simp
    | true =>
      by_cases signal : 0 < termSignal.toInt
      · have positive : decide (termSignal > 0) = true := by
          simp [Int64.lt_iff_toInt_lt, zero_toInt, signal]
        have exact : ((0 : Int64) - termSignal).toInt = -termSignal.toInt := by
          rw [toInt_sub (by unfold Fits; rw [zero_toInt]; omega), zero_toInt]; omega
        simp only [Bool.false_eq_true, ↓reduceIte, Bool.true_and, positive, decide_eq_true_eq.mpr signal]
        exact exact
      · have nonpos : ¬ (termSignal > 0) := by
          simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, zero_toInt]; omega
        simp [nonpos, signal]

/-- Neither an exit nor a signal: the caller's fallback, untouched. -/
theorem exit_status_fallback (exitCode termSignal fallback : Int64) (signaled : Bool)
    (none : signaled = false ∨ termSignal.toInt ≤ 0) :
    processExitStatus false exitCode signaled termSignal fallback = fallback := by
  rcases none with rfl | quiet
  · simp [processExitStatus]
  · have off : ¬ (termSignal > 0) := by
      simp only [gt_iff_lt, Int64.lt_iff_toInt_lt, zero_toInt]; omega
    simp [processExitStatus, off]

/-- `runStatus`: a dead handle is -1, a run ended by a signal is -2 whatever its code, and
    only a run with no signal reports its exit code. -/
theorem capture_status_exact (live : Bool) (exitCode termSignal : Int64) :
    captureStatusOutcome live exitCode termSignal =
      if live then (if 0 < termSignal.toInt then -2 else exitCode) else -1 := by
  cases live <;> simp [captureStatusOutcome, Int64.lt_iff_toInt_lt, zero_toInt]

/-- `runSignal`: the answer is the signal number, never negative, or -1 for a dead handle
    or a signal number that is not one. -/
theorem capture_signal_exact (live : Bool) (termSignal : Int64) :
    captureSignalOutcome live termSignal =
      if live = true ∧ 0 ≤ termSignal.toInt then termSignal else -1 := by
  cases live <;> simp [captureSignalOutcome, Int64.le_iff_toInt_le, zero_toInt]

/-- No stream outside 0 to 2 opens anything. -/
theorem stdio_outside_is_bad (stream : Int64) (isPipe isNull reads writes hasPath : Bool)
    (outside : stream.toInt < 0 ∨ 2 < stream.toInt) :
    stdioModeKind stream isPipe isNull reads writes hasPath = stdioBad := by
  have out : (stream < 0 || stream > 2) = true := by
    simp only [Bool.or_eq_true, decide_eq_true_eq, gt_iff_lt, Int64.lt_iff_toInt_lt, zero_toInt, two]
    exact outside
  simp [stdioModeKind, out]

/-- Standard input is never opened for writing and never kept as an output pipe, and it
    reads a file only when a path follows `<`. -/
theorem stdio_input_exact (isPipe isNull reads writes hasPath : Bool) :
    stdioModeKind 0 isPipe isNull reads writes hasPath =
      if isNull then stdioNul else if reads && hasPath then stdioReadFile else stdioBad := by
  cases isPipe <;> cases isNull <;> cases reads <;> cases writes <;> cases hasPath <;> rfl

/-- Standard output and standard error are never opened for reading, and they write a file
    only when a path follows `>`. -/
theorem stdio_output_exact (stream : Int64) (isPipe isNull reads writes hasPath : Bool)
    (output : stream = 1 ∨ stream = 2) :
    stdioModeKind stream isPipe isNull reads writes hasPath =
      if isNull then stdioNul else if isPipe then stdioKeep
      else if writes && hasPath then stdioWriteFile else stdioBad := by
  rcases output with rfl | rfl <;>
    cases isPipe <;> cases isNull <;> cases reads <;> cases writes <;> cases hasPath <;> rfl

/-- `runArgv` stops draining at its cap: another chunk is taken only below it. -/
theorem tail_more_iff (taken cap : Int64) (ready : Bool) :
    captureTailMore taken cap ready = true ↔ ready = true ∧ taken.toInt < cap.toInt := by
  simp [captureTailMore, Int64.lt_iff_toInt_lt]

/-- The tree freeze never adds this process or one it already holds, and adds no process
    that neither its group nor its parent ties to the set. -/
theorem tree_add_iff (groupInSet parentInSet isSelf alreadyInSet : Bool) :
    treeShouldAdd groupInSet parentInSet isSelf alreadyInSet = true ↔
      (groupInSet = true ∨ parentInSet = true) ∧ isSelf = false ∧ alreadyInSet = false := by
  cases groupInSet <;> cases parentInSet <;> cases isSelf <;> cases alreadyInSet <;> decide

/-- The tree freeze ends: another snapshot is taken only below the round limit. -/
theorem freeze_more_iff (grew : Bool) (round maxRounds : Int64) :
    treeFreezeMore grew round maxRounds = true ↔ grew = true ∧ round.toInt < maxRounds.toInt := by
  simp [treeFreezeMore, Int64.lt_iff_toInt_lt]

/-- A group is killed only when its leader was seen to exit unreaped (`look = 1`): when the
    host already reaped it the process id may be reused, and it is only waited for. -/
theorem reap_action_exact (look : Int64) :
    processReapAction look =
      if look = 1 then reapKillAndWait else if look.toInt < 0 then reapWaitOnly else reapNone := by
  simp [processReapAction, Int64.lt_iff_toInt_lt, zero_toInt]

theorem reap_kills_only_seen_exit (look : Int64) :
    processReapAction look = 2 ↔ look = 1 := by
  rw [reap_action_exact]
  by_cases seen : look = 1
  · simp [seen, reapKillAndWait]
  · simp only [seen, if_false, iff_false]
    split <;> decide

end runtime.ProcessRulesProofs
