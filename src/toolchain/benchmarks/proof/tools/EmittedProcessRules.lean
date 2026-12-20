/- [IR-LEAN-PROCESS-RULES] [BUILTIN-PROCESS-KILL] [BUILTIN-PROCESS-RECYCLE] [BUILTIN-PROCESS-RELEASE]
   [BUILTIN-PROCESS-ORPHANS] [BUILTIN-PROCESS-STATUS] [BUILTIN-PROCESS-SPAWN-ARGV] [BUILTIN-PROCESS-TREE]
   Proves all 13 compiled C pure decisions in `system_runtime.c` (`process_rules.h`):
   handle liveness, kill/reap/exit/capture status outcomes, watchdog replacement/room,
   `spawnArgv` stdio dispatch + `runArgv` tail drain (#786), and tree-freeze membership/bounds (#787).
   `EmittedProcessRt` is generated on every run by `scripts/proof/process-rules-ir-lean.sh`. -/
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

private theorem bAnd (a b : Bool) :
    binary .and 1 (.int (if a then 1 else 0)) (.int (if b then 1 else 0)) =
    .ok (.int (if a && b then 1 else 0)) := by cases a <;> cases b <;> rfl
private theorem izFlag (b : Bool) : isZeroVal (.int (if b then 1 else 0)) = !b := by
  cases b <;> rfl
private theorem selDef (env : Env) (c t f : Nat) :
    selected env c t f =
      (match evalOp env c with
       | .error e => .error e
       | .ok v => if isZeroVal v then evalOp env f else evalOp env t) := by
  unfold selected; dsimp [Bind.bind, Except.bind]; cases evalOp env c with
  | error _ => rfl
  | ok v => dsimp only; cases isZeroVal v <;> rfl
private theorem okIf (c : Bool) (a b : Val) :
    (if c then (Except.ok a : Except Fault Val) else .ok b) = .ok (if c then a else b) := by
  cases c <;> rfl
private theorem intIf (c : Bool) (a b : Int) :
    (if c then Val.int a else Val.int b) = Val.int (if c then a else b) := by cases c <;> rfl
private theorem s64_0 : asSigned 64 0 = 0 := rfl
private theorem u64_2 : unsigned 64 2 = 2 := rfl

local macro "dsimp_step" : tactic =>
  `(tactic| dsimp [forcePrefix, forceVal, execBody, settledWhen, execInstr, execPure,
      Instr.changesState, ofTwo, evalOp, lookupReg, bound, LlvmSubset.compare,
      leave, Ty.bits, MonadLiftT.monadLift, liftM,
      MonadLift.monadLift, StateT.lift, StateT.bind, StateT.pure, Pure.pure,
      Bind.bind, Functor.map, Except.pure, Except.map, Except.bind])

local macro "unfold_run" : tactic =>
  `(tactic| (
      dsimp [run, EmittedProcessRt.module,
        EmittedProcessRt.«osp_stdio_mode_kind», EmittedProcessRt.«osp_capture_tail_more»,
        EmittedProcessRt.«osp_tree_freeze_more», EmittedProcessRt.«osp_process_reap_action»,
        EmittedProcessRt.fn8, EmittedProcessRt.fn9, EmittedProcessRt.fn11, EmittedProcessRt.fn12,
        runBlocks, flag, List.append, List.zip, List.zipWith, List.length,
        List.get?Internal, getElem?]
      try dsimp_step
      repeat first
        | (rw [bAnd]; try dsimp_step)
        | (rw [selDef]; try dsimp_step)
        | (rw [izFlag]; try dsimp_step)
        | (rw [okIf]; try dsimp_step)
        | (rw [intIf]; try dsimp_step)
        | (rw [s64_0]; try dsimp_step)
        | (rw [u64_2]; try dsimp_step)))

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

/-! ### `osp_process_exit_status` [BUILTIN-PROCESS-STATUS] (#788) -/

private theorem wrap_64_in_range (v : Int)
    (hlo : Int.negOfNat (2 ^ 63) ≤ v) (hhi : v < Int.ofNat (2 ^ 63)) :
    wrap 64 v = v := by
  have h1 : intLe (Int.negOfNat (2 ^ 63)) v = true := (intLe_iff _ _).mpr hlo
  have h2 : intLt v (Int.ofNat (2 ^ 63)) = true := (intLt_iff _ _).mpr hhi
  change (forceNat (2 ^ 63) fun half =>
    if intLe (Int.negOfNat half) v && intLt v (Int.ofNat half) then v else fastBmod 64 v) = v
  rw [forceNat_eq, h1, h2]
  rfl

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

/-- Every positive 64-bit signal death (`0 < sig < 2^63`) reports `-sig < 0`,
    guaranteed strictly negative and disjoint from every normal exit code `0..255`. -/
theorem exit_status_signal_negative_forall (exitCode termSignal fallback : Int)
    (hpos : 0 < termSignal) (hhi : termSignal < Int.ofNat (2 ^ 63)) :
    run EmittedProcessRt.«osp_process_exit_status»
      [flag false, .int exitCode, flag true, .int termSignal, .int fallback] =
      .ok (.int (-termSignal)) ∧ -termSignal < 0 := by
  have hneg_zero : Int.negOfNat (2 ^ 63) ≤ (0 : Int) := by decide
  have hsig_signed : asSigned 64 termSignal = termSignal :=
    wrap_64_in_range termSignal (Int.le_trans hneg_zero (Int.le_of_lt hpos)) hhi
  have hsig_pos : intLt 0 (asSigned 64 termSignal) = true := by
    rw [hsig_signed]; exact (intLt_iff _ _).mpr hpos
  have hneg_lt0 : -termSignal < 0 := Int.neg_lt_neg hpos
  have hzero_lt_max : (0 : Int) < Int.ofNat (2 ^ 63) := by decide
  have hneg_lo : Int.negOfNat (2 ^ 63) ≤ -termSignal := by
    have hlt : -(Int.ofNat (2 ^ 63)) < -termSignal := Int.neg_lt_neg hhi
    exact Int.le_of_lt hlt
  have hsub : wrap 64 (signedSubFast 65 0 termSignal) = -termSignal := by
    rw [signedSubFast_eq_sub, Int.zero_sub]
    exact wrap_64_in_range (-termSignal) hneg_lo (Int.lt_trans hneg_lt0 hzero_lt_max)
  refine ⟨?_, hneg_lt0⟩
  rw [exit_status_exact, hsig_pos, hsub]
  rfl

/-- Without a normal exit or positive signal, `osp_process_exit_status` ALWAYS returns `fallback`. -/
theorem exit_status_fallback_forall (signaled : Bool) (exitCode termSignal fallback : Int)
    (hno : (signaled && intLt 0 (asSigned 64 termSignal)) = false) :
    run EmittedProcessRt.«osp_process_exit_status»
      [flag false, .int exitCode, flag signaled, .int termSignal, .int fallback] =
      .ok (.int fallback) := by
  rw [exit_status_exact, hno]
  rfl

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

/-- Any live capture terminated by a positive signal ALWAYS returns `-2` (disjoint from exit codes). -/
theorem capture_status_signal_disjoint_forall (exitCode termSignal : Int)
    (hpos : intLt 0 (asSigned 64 termSignal) = true) :
    run EmittedProcessRt.«osp_capture_status_outcome» [flag true, .int exitCode, .int termSignal] =
      .ok (.int (-2)) := by
  rw [capture_status_exact, hpos]
  rfl

/-- Any live capture without a positive signal ALWAYS preserves its exact exit code. -/
theorem capture_status_normal_forall (exitCode termSignal : Int)
    (hno : intLt 0 (asSigned 64 termSignal) = false) :
    run EmittedProcessRt.«osp_capture_status_outcome» [flag true, .int exitCode, .int termSignal] =
      .ok (.int exitCode) := by
  rw [capture_status_exact, hno]
  rfl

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

/-- Every non-negative 64-bit signal (`0 ≤ sig < 2^63`) on a live handle is returned verbatim. -/
theorem capture_signal_nonneg_exact_forall (termSignal : Int)
    (hnonneg : 0 ≤ termSignal) (hhi : termSignal < Int.ofNat (2 ^ 63)) :
    run EmittedProcessRt.«osp_capture_signal_outcome» [flag true, .int termSignal] =
      .ok (.int termSignal) := by
  have hneg_zero : Int.negOfNat (2 ^ 63) ≤ (0 : Int) := by decide
  have hsigned : asSigned 64 termSignal = termSignal :=
    wrap_64_in_range termSignal (Int.le_trans hneg_zero hnonneg) hhi
  have hnot_lt : intLt termSignal (-1) = false := by
    cases h : intLt termSignal (-1)
    · rfl
    · have hlt : termSignal < -1 := (intLt_iff _ _).mp h
      have hneg1 : (-1 : Int) < 0 := by decide
      exact False.elim (Int.lt_irrefl 0 (Int.lt_of_le_of_lt hnonneg (Int.lt_trans hlt hneg1)))
  rw [capture_signal_exact, hsigned, hnot_lt]
  have hwrap : wrap 64 termSignal = termSignal :=
    wrap_64_in_range termSignal (Int.le_trans hneg_zero hnonneg) hhi
  change Except.ok (Val.int (wrap 64 termSignal)) = Except.ok (Val.int termSignal)
  rw [hwrap]

/-! ### `osp_stdio_mode_kind` & `osp_capture_tail_more` [BUILTIN-PROCESS-SPAWN-ARGV] (#786) -/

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
  unfold_run
  cases intLt 2 (unsigned 64 stream) <;> cases isNull <;> cases intEq (asSigned 64 stream) 0 <;>
    cases isPipe <;> cases reads <;> cases writes <;> cases hasPath <;> kernel_rfl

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
  unfold_run; try kernel_rfl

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
  unfold_run; try kernel_rfl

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

private def reapTail (look : Int) (isOne : Bool) (shrVal : Except Fault Val) :=
  let env : Env := [(4, flag isOne), (3, .int 2), (2, .int 63), (1, .int 1), (0, .int look)]
  let body : M Env := do
    let regs ← liftM (bound env 5 shrVal)
    forcePrefix 1 regs fun regs => execBody noCalls 4 [.select 6 4 3 5] regs
  let finish : M Val := do
    let regs ← body
    let next ← liftM (leave EmittedProcessRt.fn12 regs (.ret (some 6)))
    match next with
    | .inl v => pure v
    | .inr (block, regs) => runBlocks noCalls 4 EmittedProcessRt.fn12 15 block regs
  (finish St.empty).map (·.1)

theorem reap_action_exact (look : Int) :
    run EmittedProcessRt.«osp_process_reap_action» [.int look] =
      match logicalShr 64 look 63 with
      | .ok n => .ok (.int (if intEq (wrap 64 look) 1 then 2 else wrap 64 n))
      | .error f => .error f := by
  have step : run EmittedProcessRt.«osp_process_reap_action» [.int look] =
      reapTail look (intEq (wrap 64 look) 1) (binary .lshr 64 (.int look) (.int 63)) := by
    kernel_rfl
  have hbin : binary .lshr 64 (.int look) (.int 63) =
      match logicalShr 64 look 63 with
      | .ok n => .ok (.int (wrap 64 n))
      | .error f => .error f := by
    simp only [binary]; cases logicalShr 64 look 63 <;> rfl
  have htail : ∀ (b : Bool) (r : Except Fault Int),
      reapTail look b (match r with | .ok n => .ok (.int (wrap 64 n)) | .error f => .error f) =
        match r with | .ok n => .ok (.int (if b then 2 else wrap 64 n)) | .error f => .error f := by
    intro b r; cases r <;> cases b <;> kernel_rfl
  exact Eq.trans step (Eq.trans (congrArg (reapTail look (intEq (wrap 64 look) 1)) hbin) (htail _ _))

theorem reap_action_nonneg_not_one_none (u : Nat) (hlt : u < 2 ^ 63) (hne : u ≠ 1) :
    run EmittedProcessRt.«osp_process_reap_action» [.int (.ofNat u)] = .ok (.int 0) := by
  have hwrap : wrap 64 (.ofNat u) = .ofNat u :=
    wrap_64_in_range (.ofNat u) (Int.le_trans (by decide) (Int.natCast_nonneg u)) (Int.ofNat_lt.mpr hlt)
  have huns : unsigned 64 (.ofNat u) = .ofNat u := by
    change Int.ofNat u % Int.ofNat (2 ^ 64) = Int.ofNat u
    exact Int.emod_eq_of_lt (Int.natCast_nonneg u) (Int.ofNat_lt.mpr (Nat.lt_trans hlt (by decide)))
  have hshr : logicalShr 64 (.ofNat u) 63 = .ok 0 := by
    simp only [logicalShr, huns]
    change Except.ok (Int.ofNat (quotientAt 64 u (2 ^ 63))) = Except.ok 0
    rw [quotientAt_eq_div _ _ _ (by decide), Nat.div_eq_of_lt hlt]; rfl
  have hneq : intEq (wrap 64 (.ofNat u)) 1 = false := by
    rw [hwrap]; change Nat.beq u 1 = false
    cases h : Nat.beq u 1 with
    | false => rfl
    | true => exact False.elim (hne (Nat.eq_of_beq_eq_true h))
  rw [reap_action_exact, hshr, hneq]; rfl

theorem reap_action_seen_exit : run EmittedProcessRt.«osp_process_reap_action» [.int 1] = .ok (.int 2) := by kernel_rfl
theorem reap_action_running_never_reaped : run EmittedProcessRt.«osp_process_reap_action» [.int 0] = .ok (.int 0) := by kernel_rfl
theorem reap_action_host_reaped_no_kill : run EmittedProcessRt.«osp_process_reap_action» [.int (-1)] = .ok (.int 1) := by kernel_rfl

end EmittedProcessRules
