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

private def exitStatusTail (exited signaled sigPos : Bool) (exitCode termSignal fallback : Int) :=
  (runBlocks noCalls 4 EmittedProcessRt.fn5 16
    ⟨[], [.bin 7 .and (.int 1) 2 6, .bin 8 .sub (.int 64) 5 3,
          .select 9 7 8 4, .select 10 0 1 9], .ret (some 10)⟩
    [(6, flag sigPos), (5, .int 0), (0, flag exited), (1, .int exitCode),
     (2, flag signaled), (3, .int termSignal), (4, .int fallback)]
    St.empty).map (·.1)

/-- For EVERY combination of flags and arbitrary 64-bit exit code, signal, and
    fallback, `osp_process_exit_status` returns `exitCode` on normal exit,
    `-termSignal` when terminated by a positive signal, and `fallback` otherwise. -/
theorem exit_status_exact (exited signaled : Bool) (exitCode termSignal fallback : Int) :
    run EmittedProcessRt.«osp_process_exit_status»
      [flag exited, .int exitCode, flag signaled, .int termSignal, .int fallback] =
      .ok (.int (if exited then exitCode
                 else if signaled && intLt 0 (asSigned 64 termSignal)
                 then wrap 64 (signedSubFast 65 0 termSignal)
                 else fallback)) := by
  have step : run EmittedProcessRt.«osp_process_exit_status»
      [flag exited, .int exitCode, flag signaled, .int termSignal, .int fallback] =
      exitStatusTail exited signaled (intLt 0 (asSigned 64 termSignal))
        exitCode termSignal fallback := by kernel_rfl
  refine Eq.trans step ?_
  cases exited <;> cases signaled <;> cases intLt 0 (asSigned 64 termSignal) <;> kernel_rfl

/-- Normal exits ALWAYS keep their exact code, never colliding with signals. -/
theorem exit_status_exited_forall (signaled : Bool) (exitCode termSignal fallback : Int) :
    run EmittedProcessRt.«osp_process_exit_status»
      [flag true, .int exitCode, flag signaled, .int termSignal, .int fallback] =
      .ok (.int exitCode) :=
  exit_status_exact true signaled exitCode termSignal fallback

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

private def captureStatusTail (live sigPos : Bool) (exitCode termSignal : Int) :=
  (runBlocks noCalls 4 EmittedProcessRt.fn6 16
    ⟨[], [.select 7 6 4 1, .select 8 0 7 5], .ret (some 8)⟩
    [(6, flag sigPos), (5, .int (-1)), (4, .int (-2)), (3, .int 0),
     (0, flag live), (1, .int exitCode), (2, .int termSignal)]
    St.empty).map (·.1)

/-- For EVERY liveness flag, exit code, and terminating signal, `runStatus`
    returns `-1` on a dead handle, `-2` on any positive signal, and `exitCode`
    otherwise. -/
theorem capture_status_exact (live : Bool) (exitCode termSignal : Int) :
    run EmittedProcessRt.«osp_capture_status_outcome» [flag live, .int exitCode, .int termSignal] =
      .ok (.int (if live then (if intLt 0 (asSigned 64 termSignal) then -2 else exitCode)
                 else -1)) := by
  have step : run EmittedProcessRt.«osp_capture_status_outcome»
      [flag live, .int exitCode, .int termSignal] =
      captureStatusTail live (intLt 0 (asSigned 64 termSignal)) exitCode termSignal := by
    kernel_rfl
  refine Eq.trans step ?_
  cases live <;> cases intLt 0 (asSigned 64 termSignal) <;> kernel_rfl

/-- A dead capture handle ALWAYS returns `-1` for every exit code and signal. -/
theorem capture_status_dead_forall (exitCode termSignal : Int) :
    run EmittedProcessRt.«osp_capture_status_outcome» [flag false, .int exitCode, .int termSignal] =
      .ok (.int (-1)) :=
  capture_status_exact false exitCode termSignal

private def captureSignalTail (live : Bool) (termSignal : Int) (clamped : Except Fault Val) :=
  let env : Env := [(2, .int (-1)), (0, flag live), (1, .int termSignal)]
  let body : M Env := do
    let regs ← liftM (bound env 3 clamped)
    forcePrefix 1 regs fun regs => execBody noCalls 4 [.select 4 0 3 2] regs
  let finish : M Val := do
    let regs ← body
    let next ← liftM (leave EmittedProcessRt.fn7 regs (.ret (some 4)))
    match next with
    | .inl v => pure v
    | .inr (block, regs) => runBlocks noCalls 4 EmittedProcessRt.fn7 15 block regs
  (finish St.empty).map (·.1)

/-- For EVERY liveness flag and arbitrary 64-bit signal value, `runSignal`
    returns `-1` on a dead handle and clamps negative signals to `-1` while
    preserving every non-negative signal (`0` for normal exit, `N` for signal `N`). -/
theorem capture_signal_exact (live : Bool) (termSignal : Int) :
    run EmittedProcessRt.«osp_capture_signal_outcome» [flag live, .int termSignal] =
      .ok (.int (if live then
        wrap 64 (if intLt (asSigned 64 termSignal) (-1) then -1 else asSigned 64 termSignal)
        else -1)) := by
  have step : run EmittedProcessRt.«osp_capture_signal_outcome» [flag live, .int termSignal] =
      captureSignalTail live termSignal (binary .smax 64 (.int termSignal) (.int (-1))) := by
    kernel_rfl
  have smaxVal : binary .smax 64 (.int termSignal) (.int (-1)) =
      .ok (.int (wrap 64 (if intLt (asSigned 64 termSignal) (-1) then -1 else asSigned 64 termSignal))) := by
    simp only [binary, forceInt_eq]
    kernel_rfl
  refine Eq.trans step (Eq.trans (congrArg (captureSignalTail live termSignal) smaxVal) ?_)
  cases live <;> kernel_rfl

/-- A dead capture handle ALWAYS returns `-1` from `runSignal` for every signal. -/
theorem capture_signal_dead_forall (termSignal : Int) :
    run EmittedProcessRt.«osp_capture_signal_outcome» [flag false, .int termSignal] =
      .ok (.int (-1)) :=
  capture_signal_exact false termSignal

/-- Every negative signed 64-bit signal on a live handle is refused (`-1`). -/
theorem capture_signal_negative_refused_forall (termSignal : Int)
    (neg : asSigned 64 termSignal < 0) :
    run EmittedProcessRt.«osp_capture_signal_outcome» [flag true, .int termSignal] =
      .ok (.int (-1)) := by
  rw [capture_signal_exact]
  have hclamp : (if intLt (asSigned 64 termSignal) (-1) then -1 else asSigned 64 termSignal) = -1 := by
    split
    · rfl
    · rename_i hnot
      have hge : ¬ (asSigned 64 termSignal < -1) := fun hlt => hnot ((intLt_iff _ _).mpr hlt)
      exact Int.le_antisymm (Int.le_sub_one_of_lt neg) (Int.le_of_not_gt hge)
  rw [hclamp]
  rfl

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
