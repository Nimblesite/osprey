/- [IR-LEAN-PROCESS-RULES] [BUILTIN-PROCESS-KILL] [BUILTIN-PROCESS-RECYCLE] [BUILTIN-PROCESS-RELEASE]
   [BUILTIN-PROCESS-ORPHANS]
   Proves the compiled C of the process table's pure decisions in
   `src/toolchain/compiler/runtime/system_runtime.c` (declared in `process_rules.h`),
   the functions `kill_process`, `await_process` and `cleanup_process` call:
   - `osp_process_kill_outcome`: for EVERY combination of its three flags, killProcess
     is -1 for a dead handle whatever else holds, -2 only when the platform refused to
     end a running tree, and 0 otherwise, so killing twice and killing after a natural
     exit are Success.
   - `osp_process_handle_live`: a handle is live only in a slot holding its own number,
     so a released handle stays dead after a later handle reuses its slot, and handle 0
     and negative handles are never live.
   - `osp_process_record_freed`: a record is freed only by the last use after
     `cleanupProcess` took it out of the table, so an `awaitProcess` still holding it
     never reads freed memory [BUILTIN-PROCESS-RELEASE].
   - `osp_guard_replace` and `osp_guard_has_room`: the child watchdog is replaced only
     when there is none or its peer is gone, never while it lives (that would end every
     child), and a full table refuses another group [BUILTIN-PROCESS-ORPHANS].

   `EmittedProcessRt` is generated on every run by `scripts/proof/process-rules-ir-lean.sh`
   from clang-compiled LLVM IR of `system_runtime.c` via `ir_lean`. -/
import LlvmSubset
import EmittedProcessRt

namespace EmittedProcessRules
open LlvmSubset

/-- The rules call nothing. -/
def noCalls : CallFn := fun _ _ => fault .noFunction

/-- Run compiled function `index` of `EmittedProcessRt` on `args`; its return value. -/
def run (index : Nat) (args : List Val) : Except Fault Val :=
  match EmittedProcessRt.module.funcs[index]? with
  | some ⟨entry :: rest⟩ =>
    (runBlocks noCalls 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args) St.empty).map (·.1)
  | _ => .error .noFunction

/-- A C `bool` argument. -/
def flag (b : Bool) : Val := .int (if b then 1 else 0)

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

theorem kill_running_ended :
    run EmittedProcessRt.«osp_process_kill_outcome» [flag true, flag true, flag false]
      = .ok (.int 0) := by kernel_rfl

theorem kill_running_refused :
    run EmittedProcessRt.«osp_process_kill_outcome» [flag true, flag true, flag true]
      = .ok (.int (-2)) := by kernel_rfl

/-! ### `osp_process_handle_live` (occupant's number, then the handle asked about) -/

theorem live_own_handle :
    run EmittedProcessRt.«osp_process_handle_live» [.int 1001, .int 1001] = .ok (.int 1) := by
  kernel_rfl
theorem live_first_handle :
    run EmittedProcessRt.«osp_process_handle_live» [.int 1, .int 1] = .ok (.int 1) := by
  kernel_rfl
/-- Handle 1001 was released and handle 2001 now holds slot 1: 1001 stays dead. -/
theorem dead_after_slot_reuse :
    run EmittedProcessRt.«osp_process_handle_live» [.int 2001, .int 1001] = .ok (.int 0) := by
  kernel_rfl
/-- A handle not yet issued is not live in a slot an older handle holds. -/
theorem dead_before_issue :
    run EmittedProcessRt.«osp_process_handle_live» [.int 1001, .int 2001] = .ok (.int 0) := by
  kernel_rfl
theorem dead_zero_handle :
    run EmittedProcessRt.«osp_process_handle_live» [.int 0, .int 0] = .ok (.int 0) := by
  kernel_rfl
theorem dead_negative_handle :
    run EmittedProcessRt.«osp_process_handle_live» [.int (-5), .int (-5)] = .ok (.int 0) := by
  kernel_rfl

/-! ### `osp_process_record_freed` (uses left, then whether the record left the table) -/

/-- The last use to finish after the release frees the record. -/
theorem freed_by_last_use :
    run EmittedProcessRt.«osp_process_record_freed» [.int 0, flag true] = .ok (.int 1) := by
  kernel_rfl
/-- A release while an await still holds the record leaves it to that await. -/
theorem kept_while_used :
    run EmittedProcessRt.«osp_process_record_freed» [.int 1, flag true] = .ok (.int 0) ∧
    run EmittedProcessRt.«osp_process_record_freed» [.int 7, flag true] = .ok (.int 0) := by
  constructor <;> kernel_rfl
/-- A record still in the table is never freed, however many uses come and go. -/
theorem kept_in_table :
    run EmittedProcessRt.«osp_process_record_freed» [.int 0, flag false] = .ok (.int 0) ∧
    run EmittedProcessRt.«osp_process_record_freed» [.int 2, flag false] = .ok (.int 0) := by
  constructor <;> kernel_rfl

/-! ### `osp_guard_replace` (connected, then whether the peer is gone) -/

/-- Replace exactly when there is no watchdog or its peer is gone. -/
theorem replace_exact (connected peerGone : Bool) :
    run EmittedProcessRt.«osp_guard_replace» [flag connected, flag peerGone]
      = .ok (.int (if !connected || peerGone then 1 else 0)) := by
  cases connected <;> cases peerGone <;> kernel_rfl
/-- A live watchdog that failed a send for another reason is kept. -/
theorem live_watchdog_kept :
    run EmittedProcessRt.«osp_guard_replace» [flag true, flag false] = .ok (.int 0) := by
  kernel_rfl

/-! ### `osp_guard_has_room` (groups held, then capacity) -/

theorem room_below_capacity :
    run EmittedProcessRt.«osp_guard_has_room» [.int 0, .int 4096] = .ok (.int 1) ∧
    run EmittedProcessRt.«osp_guard_has_room» [.int 4095, .int 4096] = .ok (.int 1) := by
  constructor <;> kernel_rfl
theorem full_table_refused :
    run EmittedProcessRt.«osp_guard_has_room» [.int 4096, .int 4096] = .ok (.int 0) ∧
    run EmittedProcessRt.«osp_guard_has_room» [.int 5000, .int 4096] = .ok (.int 0) := by
  constructor <;> kernel_rfl

/-! ### `osp_process_exit_status` [BUILTIN-PROCESS-STATUS] (#788) -/

/-- Normal exits keep their exact code (including 139, never colliding with SIGSEGV). -/
theorem exit_status_normal :
    run EmittedProcessRt.«osp_process_exit_status» [flag true, .int 0, flag false, .int 0, .int (-1)] = .ok (.int 0) ∧
    run EmittedProcessRt.«osp_process_exit_status» [flag true, .int 139, flag false, .int 11, .int (-1)] = .ok (.int 139) := by
  constructor <;> kernel_rfl

/-- Signal deaths report `-N` (SIGSEGV=-11, SIGABRT=-6, SIGKILL=-9). -/
theorem exit_status_signals :
    run EmittedProcessRt.«osp_process_exit_status» [flag false, .int 0, flag true, .int 11, .int (-1)] = .ok (.int (-11)) ∧
    run EmittedProcessRt.«osp_process_exit_status» [flag false, .int 0, flag true, .int 6, .int (-1)] = .ok (.int (-6)) ∧
    run EmittedProcessRt.«osp_process_exit_status» [flag false, .int 0, flag true, .int 9, .int (-1)] = .ok (.int (-9)) := by
  refine ⟨?_, ?_, ?_⟩ <;> kernel_rfl

/-- Neither exited nor a positive signal keeps the fallback (e.g. -1 for ECHILD). -/
theorem exit_status_fallback :
    run EmittedProcessRt.«osp_process_exit_status» [flag false, .int 0, flag false, .int 9, .int (-1)] = .ok (.int (-1)) ∧
    run EmittedProcessRt.«osp_process_exit_status» [flag false, .int 0, flag true, .int 0, .int (-1)] = .ok (.int (-1)) := by
  constructor <;> kernel_rfl

/-! ### `osp_capture_status_outcome` and `osp_capture_signal_outcome` [BUILTIN-PROCESS-STATUS] -/

/-- A dead capture handle is refused by both runStatus and runSignal. -/
theorem capture_dead_handle_refused :
    run EmittedProcessRt.«osp_capture_status_outcome» [flag false, .int 0, .int 0] = .ok (.int (-1)) ∧
    run EmittedProcessRt.«osp_capture_status_outcome» [flag false, .int 0, .int 11] = .ok (.int (-1)) ∧
    run EmittedProcessRt.«osp_capture_signal_outcome» [flag false, .int 0] = .ok (.int (-1)) ∧
    run EmittedProcessRt.«osp_capture_signal_outcome» [flag false, .int 11] = .ok (.int (-1)) := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-- Normal exit 139 and SIGSEGV (11) never collide in runStatus / runSignal. -/
theorem capture_exit_vs_signal_disjoint :
    run EmittedProcessRt.«osp_capture_status_outcome» [flag true, .int 139, .int 0] = .ok (.int 139) ∧
    run EmittedProcessRt.«osp_capture_signal_outcome» [flag true, .int 0] = .ok (.int 0) ∧
    run EmittedProcessRt.«osp_capture_status_outcome» [flag true, .int 139, .int 11] = .ok (.int (-2)) ∧
    run EmittedProcessRt.«osp_capture_signal_outcome» [flag true, .int 11] = .ok (.int 11) := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-- A negative signal value on a live handle is refused rather than returned. -/
theorem capture_negative_signal_refused :
    run EmittedProcessRt.«osp_capture_signal_outcome» [flag true, .int (-9)] = .ok (.int (-1)) := by
  kernel_rfl

end EmittedProcessRules
