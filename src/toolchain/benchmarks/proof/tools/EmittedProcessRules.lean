/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-PROCESS-RULES] [BUILTIN-PROCESS-KILL] [BUILTIN-PROCESS-RECYCLE] [BUILTIN-PROCESS-RELEASE]
   [BUILTIN-PROCESS-ORPHANS] [BUILTIN-PROCESS-SPAWN-ARGV] [BUILTIN-PROCESS-TREE]
   Proves the compiled C pure decisions in `system_runtime.c` (`process_rules.h`):
   handle liveness, kill and reap outcomes, watchdog replacement/room, `spawnArgv` stdio
   dispatch + `runArgv` tail drain (#786), and tree-freeze membership/bounds (#787). The
   three decisions about exit statuses are in `EmittedProcessStatus.lean`.
   `EmittedProcessRt` is generated on every run by `scripts/proof/process-rules-ir-lean.sh`.

   WHAT THIS IS ABOUT: the rules as the gate's clang compiles `system_runtime.c` with the command that builds
   `bin/system_runtime.o`, nothing added. NOT COVERED: the callers of the rules.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedProcessRt

namespace EmittedProcessRules
open LlvmSubset

/-- Run compiled function `index` of `EmittedProcessRt` on `args`; its return value. -/
def run := runLeaf EmittedProcessRt.module

/-! ### `osp_process_kill_outcome` -/

/-- The exact result for every one of the eight flag combinations. -/
theorem kill_outcome_exact (live running refused : Bool) :
    run EmittedProcessRt.«osp_process_kill_outcome» [flag live, flag running, flag refused]
      = .ok (.int (if live then (if running && refused then -2 else 0) else -1)) := by
  cases live <;> cases running <;> cases refused <;> kernel_rfl

/-- A released or never-issued handle is refused, whatever the other flags say. -/
theorem kill_dead_handle (running refused : Bool) :
    run EmittedProcessRt.«osp_process_kill_outcome» [flag false, flag running, flag refused]
      = .ok (.int (-1)) := by
  cases running <;> cases refused <;> kernel_rfl

/-- A process that already finished has nothing left to end: Success. -/
theorem kill_after_exit (refused : Bool) :
    run EmittedProcessRt.«osp_process_kill_outcome» [flag true, flag false, flag refused]
      = .ok (.int 0) := by
  cases refused <;> kernel_rfl

theorem kill_running_ended : run EmittedProcessRt.«osp_process_kill_outcome» [flag true, flag true, flag false] = .ok (.int 0) := by kernel_rfl
theorem kill_running_refused : run EmittedProcessRt.«osp_process_kill_outcome» [flag true, flag true, flag true] = .ok (.int (-2)) := by kernel_rfl

/-! ### `osp_process_handle_live` (occupant's number, then the handle asked about) -/

theorem live_own_handle : run EmittedProcessRt.«osp_process_handle_live» [.int 1001, .int 1001] = .ok (.int 1) := by kernel_rfl
theorem live_first_handle : run EmittedProcessRt.«osp_process_handle_live» [.int 1, .int 1] = .ok (.int 1) := by kernel_rfl
/-- Handle 1001 was released and handle 2001 now holds slot 1: 1001 stays dead. -/
theorem dead_after_slot_reuse : run EmittedProcessRt.«osp_process_handle_live» [.int 2001, .int 1001] = .ok (.int 0) := by kernel_rfl
/-- A handle not yet issued is not live in a slot an older handle holds. -/
theorem dead_before_issue : run EmittedProcessRt.«osp_process_handle_live» [.int 1001, .int 2001] = .ok (.int 0) := by kernel_rfl
theorem dead_zero_handle : run EmittedProcessRt.«osp_process_handle_live» [.int 0, .int 0] = .ok (.int 0) := by kernel_rfl
theorem dead_negative_handle : run EmittedProcessRt.«osp_process_handle_live» [.int (-5), .int (-5)] = .ok (.int 0) := by kernel_rfl

/-! ### `osp_process_record_freed` (uses left, then whether the record left the table) -/

theorem freed_by_last_use : run EmittedProcessRt.«osp_process_record_freed» [.int 0, flag true] = .ok (.int 1) := by kernel_rfl
theorem kept_while_used :
    run EmittedProcessRt.«osp_process_record_freed» [.int 1, flag true] = .ok (.int 0) ∧
    run EmittedProcessRt.«osp_process_record_freed» [.int 7, flag true] = .ok (.int 0) := by constructor <;> kernel_rfl
theorem kept_in_table :
    run EmittedProcessRt.«osp_process_record_freed» [.int 0, flag false] = .ok (.int 0) ∧
    run EmittedProcessRt.«osp_process_record_freed» [.int 2, flag false] = .ok (.int 0) := by constructor <;> kernel_rfl

/-! ### `osp_guard_replace` & `osp_guard_has_room` -/

theorem replace_exact (connected peerGone : Bool) :
    run EmittedProcessRt.«osp_guard_replace» [flag connected, flag peerGone]
      = .ok (.int (if !connected || peerGone then 1 else 0)) := by cases connected <;> cases peerGone <;> kernel_rfl
theorem live_watchdog_kept : run EmittedProcessRt.«osp_guard_replace» [flag true, flag false] = .ok (.int 0) := by kernel_rfl
theorem room_below_capacity :
    run EmittedProcessRt.«osp_guard_has_room» [.int 0, .int 4096] = .ok (.int 1) ∧
    run EmittedProcessRt.«osp_guard_has_room» [.int 4095, .int 4096] = .ok (.int 1) := by constructor <;> kernel_rfl
theorem full_table_refused :
    run EmittedProcessRt.«osp_guard_has_room» [.int 4096, .int 4096] = .ok (.int 0) ∧
    run EmittedProcessRt.«osp_guard_has_room» [.int 5000, .int 4096] = .ok (.int 0) := by constructor <;> kernel_rfl

/-! ### `osp_stdio_mode_kind` & `osp_capture_tail_more` [BUILTIN-PROCESS-SPAWN-ARGV] (#786) -/

/-- The compiled code asks whether a word is negative by shifting its top bit down. -/
private theorem top_bit (v : Int) :
    binary .lshr 64 (.int v) (.int 63) = .ok (flag (intLt (asSigned 64 v) 0)) := by
  have under := Int.emod_lt_of_pos v (show (0 : Int) < ((2 ^ 64 : Nat) : Int) by decide)
  have above := Int.emod_nonneg v (show ((2 ^ 64 : Nat) : Int) ≠ 0 by decide)
  obtain ⟨u, same⟩ : ∃ u : Nat, v % ((2 ^ 64 : Nat) : Int) = Int.ofNat u := ⟨_, (Int.toNat_of_nonneg above).symm⟩
  rw [same] at under
  have shifted : binary .lshr 64 (.int v) (.int 63) = .ok (.int (wrap 64 (Int.ofNat (u / 2 ^ 63)))) := by
    have read : unsigned 64 v = Int.ofNat u := same
    have open' : binary .lshr 64 (.int v) (.int 63) =
        match (match unsigned 64 v with
          | .ofNat u => .ok (Int.ofNat (quotientAt 64 u (2 ^ 63)))
          | .negSucc _ => .error .unsupported : Except Fault Int) with
        | .ok n => .ok (.int (wrap 64 n))
        | .error f => .error f := by
      simp only [binary]
      kernel_rfl
    rw [open', read, ← quotientAt_eq_div 64 u (2 ^ 63) (by decide)]
  have signed : asSigned 64 v =
      if Int.ofNat u < ((2 ^ 63 : Nat) : Int) then Int.ofNat u else Int.ofNat u - ((2 ^ 64 : Nat) : Int) :=
    same ▸ wrap_opened 64 (by decide) v
  rw [shifted, signed]
  by_cases small : u < 2 ^ 63
  · have low : Int.ofNat u < ((2 ^ 63 : Nat) : Int) := Int.ofNat_lt.mpr small
    have notNeg : intLt (Int.ofNat u) 0 = false := by
      cases h : intLt (Int.ofNat u) 0
      · rfl
      · exact absurd ((intLt_iff _ _).mp h) (Int.not_lt.mpr (Int.natCast_nonneg u))
    rw [Nat.div_eq_of_lt small, if_pos low, notNeg]
    rfl
  · have one : u / 2 ^ 63 = 1 :=
      Nat.div_eq_of_lt_le (Nat.mul_comm 1 _ ▸ Nat.le_of_not_lt small) (Int.ofNat_lt.mp under)
    have high : ¬Int.ofNat u < ((2 ^ 63 : Nat) : Int) := fun low => small (Int.ofNat_lt.mp low)
    rw [one, if_neg high, (intLt_iff _ _).mpr (Int.sub_neg_of_lt under)]
    rfl

/-- The compiled stdio check is "not negative and not above 2"; the claim says "not above 2, unsigned". -/
private theorem out_of_range (v : Int) :
    intLt 2 (unsigned 64 v) = (intLt (asSigned 64 v) 0 || intLt (asSigned 64 2) (asSigned 64 v)) := by
  have under := Int.emod_lt_of_pos v (show (0 : Int) < ((2 ^ 64 : Nat) : Int) by decide)
  have above := Int.emod_nonneg v (show ((2 ^ 64 : Nat) : Int) ≠ 0 by decide)
  have read : unsigned 64 v = v % ((2 ^ 64 : Nat) : Int) := rfl
  have two : asSigned 64 2 = 2 := by kernel_rfl
  have signed : asSigned 64 v =
      if v % ((2 ^ 64 : Nat) : Int) < ((2 ^ 63 : Nat) : Int) then v % ((2 ^ 64 : Nat) : Int)
      else v % ((2 ^ 64 : Nat) : Int) - ((2 ^ 64 : Nat) : Int) := wrap_opened 64 (by decide) v
  rw [read, two, signed]
  by_cases small : v % ((2 ^ 64 : Nat) : Int) < ((2 ^ 63 : Nat) : Int)
  · have notNeg : intLt (v % ((2 ^ 64 : Nat) : Int)) 0 = false := by
      cases h : intLt (v % ((2 ^ 64 : Nat) : Int)) 0
      · rfl
      · exact absurd ((intLt_iff _ _).mp h) (Int.not_lt.mpr above)
    rw [if_pos small, notNeg, Bool.false_or]
  · have high : intLt 2 (v % ((2 ^ 64 : Nat) : Int)) = true :=
      (intLt_iff _ _).mpr (Int.lt_of_lt_of_le (by decide) (Int.not_lt.mp small))
    rw [if_neg small, high, (intLt_iff _ _).mpr (Int.sub_neg_of_lt under), Bool.true_or]

private theorem trunc_flag (b : Bool) : truncNoWrap true true 64 32 (flag b) = .ok (flag b) := by
  cases b <;> kernel_rfl

private theorem zext_flag (b : Bool) : cast .zext (.int 1) (.int 32) (flag b) = .ok (flag b) := by
  cases b <;> kernel_rfl

private theorem or_flags32 (a b : Bool) : binary .or 32 (flag a) (flag b) = .ok (flag (a || b)) := by
  cases a <;> cases b <;> kernel_rfl

/-- Exact stdio dispatch for EVERY 64-bit stream and ALL 32 flag combos (#786). -/
theorem stdio_mode_exact (stream : Int) (isPipe isNull reads writes hasPath : Bool) :
    run EmittedProcessRt.«osp_stdio_mode_kind»
      [.int stream, flag isPipe, flag isNull, flag reads, flag writes, flag hasPath] =
      .ok (.int (if intLt 2 (unsigned 64 stream) then -1
                 else if isNull then 1
                 else if intEq (asSigned 64 stream) 0 then (if reads && hasPath then 2 else -1)
                 else if isPipe then 0
                 else if writes && hasPath then 3
                 else -1)) := by
  have code : run EmittedProcessRt.«osp_stdio_mode_kind»
      [.int stream, flag isPipe, flag isNull, flag reads, flag writes, flag hasPath] =
      .ok (.int (if intEq (asSigned 32 (if intLt (asSigned 64 stream) 0 || intLt (asSigned 64 2) (asSigned 64 stream)
                     then 1 else 0)) (asSigned 32 0) then
                   (if isNull then 1
                    else if intEq (asSigned 64 stream) (asSigned 64 0) then (if reads && hasPath then 2 else -1)
                    else if isPipe then 0
                    else if writes && hasPath then 3
                    else -1)
                 else -1)) := by
    run_leaf [top_bit stream, trunc_flag _, zext_flag _, or_flags32 _ _]
  rw [code, out_of_range]
  cases (intLt (asSigned 64 stream) 0 || intLt (asSigned 64 2) (asSigned 64 stream)) <;> kernel_rfl

/-- Any stream outside `0..2` (negative or `> 2`) is ALWAYS rejected as BAD (`-1`). -/
theorem stdio_out_of_range_bad (stream : Int) (isPipe isNull reads writes hasPath : Bool)
    (hoob : intLt 2 (unsigned 64 stream) = true) :
    run EmittedProcessRt.«osp_stdio_mode_kind»
      [.int stream, flag isPipe, flag isNull, flag reads, flag writes, flag hasPath] =
      .ok (.int (-1)) := by
  rw [stdio_mode_exact, hoob]; rfl

/-- Stdin (`0`) NEVER accepts `"pipe"` or `>path` (unless `"null"` or `<path`). -/
theorem stdio_stdin_rejects_pipe_and_write (isPipe writes hasPath : Bool) :
    run EmittedProcessRt.«osp_stdio_mode_kind»
      [.int 0, flag isPipe, flag false, flag false, flag writes, flag hasPath] =
      .ok (.int (-1)) := by
  cases isPipe <;> cases writes <;> cases hasPath <;> kernel_rfl

/-- Bare `<` or `>` without a path (`hasPath = false`) is ALWAYS rejected on every stream. -/
theorem stdio_empty_path_rejected (stream : Int) (reads writes : Bool) :
    run EmittedProcessRt.«osp_stdio_mode_kind»
      [.int stream, flag false, flag false, flag reads, flag writes, flag false] =
      .ok (.int (-1)) := by
  rw [stdio_mode_exact]
  cases intLt 2 (unsigned 64 stream) <;> cases intEq (asSigned 64 stream) 0 <;>
    cases reads <;> cases writes <;> rfl

/-- For EVERY `taken`, `cap`, and `ready`, `osp_capture_tail_more` continues
    iff `ready` holds and `taken < cap` as signed 64-bit integers. -/
theorem capture_tail_more_exact (taken cap : Int) (ready : Bool) :
    run EmittedProcessRt.«osp_capture_tail_more» [.int taken, .int cap, flag ready] =
      .ok (.int (if ready && intLt (asSigned 64 taken) (asSigned 64 cap) then 1 else 0)) := by
  run_leaf []

/-- Reaching `cap` ALWAYS stops the tail drain (bounded even if a grandchild writes forever). -/
theorem capture_tail_stops_at_cap (taken cap : Int) (ready : Bool)
    (hdone : intLt (asSigned 64 taken) (asSigned 64 cap) = false) :
    run EmittedProcessRt.«osp_capture_tail_more» [.int taken, .int cap, flag ready] =
      .ok (.int 0) := by
  rw [capture_tail_more_exact, hdone]; cases ready <;> rfl

/-- An unready pipe ALWAYS stops the tail drain immediately without blocking. -/
theorem capture_tail_stops_when_unready (taken cap : Int) :
    run EmittedProcessRt.«osp_capture_tail_more» [.int taken, .int cap, flag false] =
      .ok (.int 0) :=
  capture_tail_more_exact taken cap false

/-! ### `osp_tree_should_add`, `osp_tree_freeze_more`, `osp_process_reap_action` (#787) -/

/-- Exact membership decision for ALL 16 flag combinations of `osp_tree_should_add`. -/
theorem tree_should_add_exact (groupIn parentIn isSelf already : Bool) :
    run EmittedProcessRt.«osp_tree_should_add»
      [flag groupIn, flag parentIn, flag isSelf, flag already] =
      .ok (.int (if (groupIn || parentIn) && !isSelf && !already then 1 else 0)) := by
  cases groupIn <;> cases parentIn <;> cases isSelf <;> cases already <;> kernel_rfl

/-- The tree freeze NEVER adds its own process (cannot SIGSTOP/SIGKILL self). -/
theorem tree_never_adds_self (groupIn parentIn already : Bool) :
    run EmittedProcessRt.«osp_tree_should_add»
      [flag groupIn, flag parentIn, flag true, flag already] = .ok (.int 0) := by
  cases groupIn <;> cases parentIn <;> cases already <;> kernel_rfl

/-- Already-recorded members are NEVER added again (guarantees monotone set growth). -/
theorem tree_never_adds_duplicate (groupIn parentIn isSelf : Bool) :
    run EmittedProcessRt.«osp_tree_should_add»
      [flag groupIn, flag parentIn, flag isSelf, flag true] = .ok (.int 0) := by
  cases groupIn <;> cases parentIn <;> cases isSelf <;> kernel_rfl

/-- Unrelated processes (neither in the group nor a descendant of the set) are NEVER added. -/
theorem tree_never_adds_unrelated (isSelf already : Bool) :
    run EmittedProcessRt.«osp_tree_should_add»
      [flag false, flag false, flag isSelf, flag already] = .ok (.int 0) := by
  cases isSelf <;> cases already <;> kernel_rfl

/-- Catches BOTH a descendant that left the group (`setsid`/`setpgid`) via its parent
    AND an orphan whose `setsid` parent exited via its group. -/
theorem tree_catches_escaped_and_orphan :
    run EmittedProcessRt.«osp_tree_should_add» [flag false, flag true, flag false, flag false] = .ok (.int 1) ∧
    run EmittedProcessRt.«osp_tree_should_add» [flag true, flag false, flag false, flag false] = .ok (.int 1) := by
  constructor <;> kernel_rfl

/-- For EVERY `grew`, `round`, and `maxRounds`, tree freeze takes another snapshot
    iff the prior round grew and `round < maxRounds`. -/
theorem tree_freeze_more_exact (grew : Bool) (round maxRounds : Int) :
    run EmittedProcessRt.«osp_tree_freeze_more» [flag grew, .int round, .int maxRounds] =
      .ok (.int (if grew && intLt (asSigned 64 round) (asSigned 64 maxRounds) then 1 else 0)) := by
  run_leaf []

/-- Reaching `maxRounds` ALWAYS terminates the freeze loop. -/
theorem tree_freeze_terminates_at_bound (grew : Bool) (round maxRounds : Int)
    (hdone : intLt (asSigned 64 round) (asSigned 64 maxRounds) = false) :
    run EmittedProcessRt.«osp_tree_freeze_more» [flag grew, .int round, .int maxRounds] =
      .ok (.int 0) := by
  rw [tree_freeze_more_exact, hdone]; cases grew <;> rfl

/-- A snapshot that added nothing (`grew = false`) ALWAYS stops immediately. -/
theorem tree_freeze_stops_at_fixpoint (round maxRounds : Int) :
    run EmittedProcessRt.«osp_tree_freeze_more» [flag false, .int round, .int maxRounds] =
      .ok (.int 0) :=
  tree_freeze_more_exact false round maxRounds

/-- What a single look at a process leads to, for EVERY answer `waitid` can
    give: a leader that exited has its group killed and is then reaped (2), one
    the host already reaped is only waited for (1), and nothing else is touched (0). -/
theorem reap_action_exact (look : Int) :
    run EmittedProcessRt.«osp_process_reap_action» [.int look] =
      .ok (.int (if intEq (asSigned 64 look) 1 then 2 else if intLt (asSigned 64 look) 0 then 1 else 0)) := by
  run_leaf [top_bit look]

/-- A leader that is still running is left alone, whatever other answer `waitid` gave. -/
theorem reap_action_nonneg_not_one_none (look : Int) (some' : 0 ≤ asSigned 64 look) (other : asSigned 64 look ≠ 1) :
    run EmittedProcessRt.«osp_process_reap_action» [.int look] = .ok (.int 0) := by
  have notOne : intEq (asSigned 64 look) 1 = false := by
    cases h : intEq (asSigned 64 look) 1
    · rfl
    · exact absurd ((intEq_iff _ _).mp h) other
  have notNeg : intLt (asSigned 64 look) 0 = false := by
    cases h : intLt (asSigned 64 look) 0
    · rfl
    · exact absurd ((intLt_iff _ _).mp h) (Int.not_lt.mpr some')
  rw [reap_action_exact, notOne, notNeg]
  rfl

theorem reap_action_seen_exit : run EmittedProcessRt.«osp_process_reap_action» [.int 1] = .ok (.int 2) := by kernel_rfl
theorem reap_action_running_never_reaped : run EmittedProcessRt.«osp_process_reap_action» [.int 0] = .ok (.int 0) := by kernel_rfl
theorem reap_action_host_reaped_no_kill : run EmittedProcessRt.«osp_process_reap_action» [.int (-1)] = .ok (.int 1) := by kernel_rfl

end EmittedProcessRules
