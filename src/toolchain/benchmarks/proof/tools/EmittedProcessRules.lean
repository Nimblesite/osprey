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
import LlvmSubset.Words
import EmittedProcessRt

namespace EmittedProcessRules
open LlvmSubset

/-- Run compiled function `index` of `EmittedProcessRt` on `args`; its return value. -/
def run := runLeaf EmittedProcessRt.module

/-! ### `osp_process_kill_outcome`: 0 when nothing of it runs any more, -1 for a dead handle, -2 when the platform refused -/

/-- If false: `killProcess` on a handle that is no longer live says anything but "no such process". -/
theorem kill_dead_handle (running refused : Bool) :
    run EmittedProcessRt.«osp_process_kill_outcome» [flag false, flag running, flag refused] = .ok (.int (-1)) := by
  cases running <;> cases refused <;> kernel_rfl

/-- If false: a process that still runs, because the platform refused to end it, is reported as ended. Or a failure is reported
    where nothing of the process is left. -/
theorem kill_live_handle (running refused : Bool) :
    run EmittedProcessRt.«osp_process_kill_outcome» [flag true, flag running, flag refused] =
      .ok (.int (if running && refused then -2 else 0)) := by
  cases running <;> cases refused <;> kernel_rfl

/-! ### `osp_process_handle_live` (the number of the process that holds the slot, then the handle asked about) -/

/-- If false: a program is told that its own running process is gone. -/
theorem live_own_handle {handle : Int} (word : IsInt handle) (issued : 0 < handle) :
    run EmittedProcessRt.«osp_process_handle_live» [.int handle, .int handle] = .ok (flag true) := by
  have holds : (intLt 0 (asSigned 64 handle) && intEq (asSigned 64 handle) (asSigned 64 handle)) = true := by
    rw [show asSigned 64 handle = handle from kept word, (intLt_iff _ _).mpr issued, (intEq_iff _ _).mpr rfl]; rfl
  rw [← holds]; run_leaf []

/-- If false: a handle that was let go comes back to life when another process gets its slot, so a program kills a stranger. -/
theorem dead_after_slot_reuse {holder handle : Int} (hr : IsInt holder) (hh : IsInt handle) (other : holder ≠ handle) :
    run EmittedProcessRt.«osp_process_handle_live» [.int holder, .int handle] = .ok (flag false) := by
  have fails : (intLt 0 (asSigned 64 handle) && intEq (asSigned 64 holder) (asSigned 64 handle)) = false := by
    rw [same_word hr hh, decide_eq_false other, Bool.and_false]
  rw [← fails]; run_leaf []

/-- If false: zero or a negative number, which no process ever gets, passes for a handle. -/
theorem dead_never_issued {handle : Int} (holder : Int) (word : IsInt handle) (never : handle ≤ 0) :
    run EmittedProcessRt.«osp_process_handle_live» [.int holder, .int handle] = .ok (flag false) := by
  have fails : (intLt 0 (asSigned 64 handle) && intEq (asSigned 64 holder) (asSigned 64 handle)) = false := by
    rw [show asSigned 64 handle = handle from kept word, intLt_false (Int.not_lt.mpr never), Bool.false_and]
  rw [← fails]; run_leaf []

/-! ### `osp_process_record_freed` (uses left, then whether the record left the table) -/

/-- If false: a record stays in memory for ever once it left the table and its last use is over, or it is freed before that. -/
theorem freed_by_last_use {uses : Int} (left : Bool) (word : IsInt uses) :
    run EmittedProcessRt.«osp_process_record_freed» [.int uses, flag left] = .ok (flag (decide (left = true ∧ uses = 0))) := by
  rw [Bool.decide_and, ← same_word word (by decide), Bool.decide_eq_true]; run_leaf []

/-! ### `osp_guard_replace` and `osp_guard_has_room`: the watchdog that ends the children when the program dies -/

/-- If false: a watchdog that still answers is replaced, and losing its connection it ends every child of the program. Or
    children run with no watchdog, because one that is gone, or was never there, is not replaced. -/
theorem only_a_lost_watchdog_is_replaced (connected peerGone : Bool) :
    run EmittedProcessRt.«osp_guard_replace» [flag connected, flag peerGone] =
      .ok (flag (decide (connected = false ∨ peerGone = true))) := by
  cases connected <;> cases peerGone <;> kernel_rfl

/-- If false: the watchdog writes a process group past the end of its table, or refuses one that it has room for. -/
theorem room_every {count capacity : Int} (hn : IsInt count) (hc : IsInt capacity) :
    run EmittedProcessRt.«osp_guard_has_room» [.int count, .int capacity] = .ok (flag (decide (count < capacity))) := by
  rw [← less_word hn hc]; run_leaf []

/-! ### `osp_stdio_mode_kind` [BUILTIN-PROCESS-SPAWN-ARGV] (#786)

What one stream of a child opens: 0 a pipe to the program, 1 the null device, 2 a file to read, 3 a file to write, -1 nothing.
Stream 0 is the child's input, 1 and 2 are its outputs. -/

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

private theorem stdio_answer (stream : Int) (isPipe isNull reads writes hasPath : Bool) :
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

/-- The same for a stream that a child has. -/
private theorem stdio_known {stream : Int} (word : IsInt stream) (low : 0 ≤ stream) (high : stream ≤ 2)
    (isPipe isNull reads writes hasPath : Bool) :
    run EmittedProcessRt.«osp_stdio_mode_kind»
      [.int stream, flag isPipe, flag isNull, flag reads, flag writes, flag hasPath] =
      .ok (.int (if isNull then 1
                 else if decide (stream = 0) then (if reads && hasPath then 2 else -1)
                 else if isPipe then 0
                 else if writes && hasPath then 3
                 else -1)) := by
  rw [stdio_answer, out_of_range, show asSigned 64 stream = stream from kept word, show asSigned 64 2 = 2 by kernel_rfl,
    intLt_false (Int.not_lt.mpr low), intLt_false (Int.not_lt.mpr high),
    show intEq stream 0 = decide (stream = 0) by rw [Bool.eq_iff_iff, decide_eq_true_iff]; exact intEq_iff _ _]
  rfl

/-- If false: a child is given a stream number that no child has. -/
theorem stdio_no_other_stream {stream : Int} (isPipe isNull reads writes hasPath : Bool) (word : IsInt stream)
    (outside : stream < 0 ∨ 2 < stream) :
    run EmittedProcessRt.«osp_stdio_mode_kind»
      [.int stream, flag isPipe, flag isNull, flag reads, flag writes, flag hasPath] = .ok (.int (-1)) := by
  have refused : (intLt stream 0 || intLt 2 stream) = true := by
    rw [Bool.or_eq_true, intLt_iff, intLt_iff]; exact outside
  rw [stdio_answer, out_of_range, show asSigned 64 stream = stream from kept word, show asSigned 64 2 = 2 by kernel_rfl, refused]
  rfl

/-- If false: `"null"` on one of the three streams opens something else than the null device. -/
theorem stdio_null {stream : Int} (isPipe reads writes hasPath : Bool) (word : IsInt stream) (low : 0 ≤ stream)
    (high : stream ≤ 2) :
    run EmittedProcessRt.«osp_stdio_mode_kind»
      [.int stream, flag isPipe, flag true, flag reads, flag writes, flag hasPath] = .ok (.int 1) := by
  rw [stdio_known word low high]; rfl

/-- If false: a child reads its input from something else than a named file, say from a pipe that nobody fills, so it waits for
    ever, or from a file that it was told to write. -/
theorem stdio_input_only_reads (isPipe reads writes hasPath : Bool) :
    run EmittedProcessRt.«osp_stdio_mode_kind»
      [.int 0, flag isPipe, flag false, flag reads, flag writes, flag hasPath] =
      .ok (.int (if reads && hasPath then 2 else -1)) := by
  rw [stdio_known (by decide) (by decide) (by decide)]; rfl

/-- If false: an output that is asked to reach the program goes elsewhere. -/
theorem stdio_output_pipe {stream : Int} (reads writes hasPath : Bool) (word : IsInt stream) (low : 1 ≤ stream)
    (high : stream ≤ 2) :
    run EmittedProcessRt.«osp_stdio_mode_kind»
      [.int stream, flag true, flag false, flag reads, flag writes, flag hasPath] = .ok (.int 0) := by
  rw [stdio_known word (Int.le_trans (by decide) low) high, decide_eq_false fun is => absurd (is ▸ low) (by decide)]; rfl

/-- If false: an output overwrites a file that the child was told to read, or goes to a file with no name. -/
theorem stdio_output_only_writes {stream : Int} (reads writes hasPath : Bool) (word : IsInt stream) (low : 1 ≤ stream)
    (high : stream ≤ 2) :
    run EmittedProcessRt.«osp_stdio_mode_kind»
      [.int stream, flag false, flag false, flag reads, flag writes, flag hasPath] =
      .ok (.int (if writes && hasPath then 3 else -1)) := by
  rw [stdio_known word (Int.le_trans (by decide) low) high, decide_eq_false fun is => absurd (is ▸ low) (by decide)]; rfl

/-! ### `osp_capture_tail_more`: whether to read on once the child has ended (#786) -/

/-- If false: output that is waiting, and that there is room for, is lost. -/
theorem capture_tail_takes_the_rest {taken cap : Int} (ht : IsInt taken) (hc : IsInt cap) (room : taken < cap) :
    run EmittedProcessRt.«osp_capture_tail_more» [.int taken, .int cap, flag true] = .ok (flag true) := by
  have holds : (true && intLt (asSigned 64 taken) (asSigned 64 cap)) = true := by
    rw [less_word ht hc, decide_eq_true room]; rfl
  refine Eq.trans ?_ (congrArg (Except.ok ∘ flag) holds)
  run_leaf []

/-- If false: a grandchild that writes for ever keeps the program reading for ever, and its memory grows past the cap. -/
theorem capture_tail_stops_at_cap {taken cap : Int} (ready : Bool) (ht : IsInt taken) (hc : IsInt cap) (full : cap ≤ taken) :
    run EmittedProcessRt.«osp_capture_tail_more» [.int taken, .int cap, flag ready] = .ok (flag false) := by
  have fails : (ready && intLt (asSigned 64 taken) (asSigned 64 cap)) = false := by
    rw [less_word ht hc, decide_eq_false (Int.not_lt.mpr full), Bool.and_false]
  rw [← fails]; run_leaf []

/-- If false: the program waits on a pipe with nothing in it. -/
theorem capture_tail_stops_when_unready (taken cap : Int) :
    run EmittedProcessRt.«osp_capture_tail_more» [.int taken, .int cap, flag false] = .ok (flag false) := by
  rw [show false = (false && intLt (asSigned 64 taken) (asSigned 64 cap)) from rfl]; run_leaf []

/-! ### `osp_tree_should_add` and `osp_tree_freeze_more`: stopping a child with all that it started (#787) -/

/-- If false: the program stops or kills itself together with its child. -/
theorem tree_never_adds_self (groupIn parentIn already : Bool) :
    run EmittedProcessRt.«osp_tree_should_add» [flag groupIn, flag parentIn, flag true, flag already] = .ok (flag false) := by
  cases groupIn <;> cases parentIn <;> cases already <;> kernel_rfl

/-- If false: a process is written down twice, so the list grows with every look and never settles. -/
theorem tree_never_adds_duplicate (groupIn parentIn isSelf : Bool) :
    run EmittedProcessRt.«osp_tree_should_add» [flag groupIn, flag parentIn, flag isSelf, flag true] = .ok (flag false) := by
  cases groupIn <;> cases parentIn <;> cases isSelf <;> kernel_rfl

/-- If false: a process that has nothing to do with the child is killed with it. -/
theorem tree_never_adds_unrelated (isSelf already : Bool) :
    run EmittedProcessRt.«osp_tree_should_add» [flag false, flag false, flag isSelf, flag already] = .ok (flag false) := by
  cases isSelf <;> cases already <;> kernel_rfl

/-- If false: a process that the child started outlives it: one that left the group but still has its parent, or an orphan that
    is only in the group. -/
theorem tree_catches_every_relative (groupIn parentIn : Bool) (relative : groupIn = true ∨ parentIn = true) :
    run EmittedProcessRt.«osp_tree_should_add» [flag groupIn, flag parentIn, flag false, flag false] = .ok (flag true) := by
  cases groupIn <;> cases parentIn <;> first | exact absurd relative (by decide) | kernel_rfl

/-- If false: the program stops looking while it still finds new processes, and has looks left. -/
theorem tree_freeze_looks_again {round maxRounds : Int} (hr : IsInt round) (hm : IsInt maxRounds) (left : round < maxRounds) :
    run EmittedProcessRt.«osp_tree_freeze_more» [flag true, .int round, .int maxRounds] = .ok (flag true) := by
  have holds : (true && intLt (asSigned 64 round) (asSigned 64 maxRounds)) = true := by
    rw [less_word hr hm, decide_eq_true left]; rfl
  refine Eq.trans ?_ (congrArg (Except.ok ∘ flag) holds)
  run_leaf []

/-- If false: a child that starts processes faster than they are found keeps the program looking for ever. -/
theorem tree_freeze_ends {round maxRounds : Int} (grew : Bool) (hr : IsInt round) (hm : IsInt maxRounds)
    (done : maxRounds ≤ round) :
    run EmittedProcessRt.«osp_tree_freeze_more» [flag grew, .int round, .int maxRounds] = .ok (flag false) := by
  have fails : (grew && intLt (asSigned 64 round) (asSigned 64 maxRounds)) = false := by
    rw [less_word hr hm, decide_eq_false (Int.not_lt.mpr done), Bool.and_false]
  rw [← fails]; run_leaf []

/-- If false: the program looks again after a look that found nothing new. -/
theorem tree_freeze_settles (round maxRounds : Int) :
    run EmittedProcessRt.«osp_tree_freeze_more» [flag false, .int round, .int maxRounds] = .ok (flag false) := by
  rw [show false = (false && intLt (asSigned 64 round) (asSigned 64 maxRounds)) from rfl]; run_leaf []

/-! ### `osp_process_reap_action` (what a look at the child said: 1 it has ended, 0 it runs, negative the host took it already)

2 is "kill what is left of its group, then take its exit code", 1 is "take its exit code", 0 is "leave it". -/

private theorem reap_answer (look : Int) :
    run EmittedProcessRt.«osp_process_reap_action» [.int look] =
      .ok (.int (if intEq (asSigned 64 look) 1 then 2 else if intLt (asSigned 64 look) 0 then 1 else 0)) := by
  run_leaf [top_bit look]

/-- If false: a group is killed whose leader was not seen to end. Its number may belong to a stranger by then. Or the
    processes that an ended child left behind go on. -/
theorem reap_kills_only_the_ended {look : Int} (word : IsInt look) :
    run EmittedProcessRt.«osp_process_reap_action» [.int look] = .ok (.int 2) ↔ look = 1 := by
  rw [reap_answer, show asSigned 64 look = look from kept word]
  by_cases ended : look = 1
  · rw [(intEq_iff _ _).mpr ended]; exact ⟨fun _ => ended, fun _ => rfl⟩
  · rw [show intEq look 1 = false by
      cases h : intEq look 1
      · rfl
      · exact absurd ((intEq_iff _ _).mp h) ended]
    refine ⟨fun h => ?_, fun is => absurd is ended⟩
    revert h
    cases intLt look 0 <;> exact nofun

/-- If false: a child that the host already took is waited for no more, so the program never learns that it ended. -/
theorem reap_waits_for_the_taken {look : Int} (word : IsInt look) (taken : look < 0) :
    run EmittedProcessRt.«osp_process_reap_action» [.int look] = .ok (.int 1) := by
  rw [reap_answer, show asSigned 64 look = look from kept word, (intLt_iff _ _).mpr taken,
    show intEq look 1 = false by
      cases h : intEq look 1
      · rfl
      · exact absurd ((intEq_iff _ _).mp h ▸ taken) (by decide)]
  rfl

/-- If false: a child that still runs is killed or waited for. -/
theorem reap_leaves_the_running {look : Int} (word : IsInt look) (runs : 0 ≤ look) (other : look ≠ 1) :
    run EmittedProcessRt.«osp_process_reap_action» [.int look] = .ok (.int 0) := by
  rw [reap_answer, show asSigned 64 look = look from kept word, intLt_false (Int.not_lt.mpr runs),
    show intEq look 1 = false by
      cases h : intEq look 1
      · rfl
      · exact absurd ((intEq_iff _ _).mp h) other]
  rfl

end EmittedProcessRules
