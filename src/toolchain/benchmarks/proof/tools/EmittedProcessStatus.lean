/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-PROCESS-RULES] [BUILTIN-PROCESS-STATUS] (#788)
   Proves the three compiled C decisions about how a child process ended
   (`process_rules.h`): its exit status, and what `runStatus` and `runSignal` report.
   `EmittedProcessRt` is generated on every run by `scripts/proof/process-rules-ir-lean.sh`.

   WHAT THIS IS ABOUT: the rules as the gate's clang compiles `system_runtime.c` with the command that builds
   `bin/system_runtime.o`, nothing added. NOT COVERED: the callers of the rules.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedProcessRt

namespace EmittedProcessStatus
open LlvmSubset

/-- Run compiled function `index` of `EmittedProcessRt` on `args`; its return value. -/
def run := runLeaf EmittedProcessRt.module

/-! ### `osp_process_exit_status` [BUILTIN-PROCESS-STATUS] (#788) -/

private def exitStatusTail (exited signaled sigPos : Bool) (exitCode termSignal fallback : Int) :=
  (runBlocks noCalls 4 EmittedProcessRt.fn4 16
    ⟨[], [.bin 7 .and (.int 1) 2 6, .binNoWrap 8 .sub true false (.int 64) 5 3,
          .select 9 7 8 4, .select 10 0 1 9], .ret (some 10)⟩
    [(6, flag sigPos), (5, .int 0), (0, flag exited), (1, .int exitCode),
     (2, flag signaled), (3, .int termSignal), (4, .int fallback)]
    St.empty).map (·.1)

/-- The same, once `0 - termSignal` has answered. -/
private def exitStatusRest (exited signaled sigPos : Bool) (exitCode termSignal fallback : Int)
    (negated : Except Fault Val) :=
  let env : Env := [(7, flag (signaled && sigPos)), (6, flag sigPos), (5, .int 0),
    (0, flag exited), (1, .int exitCode), (2, flag signaled), (3, .int termSignal),
    (4, .int fallback)]
  let body : M Env := do
    let regs ← liftM (bound env 8 negated)
    forcePrefix 1 regs fun regs =>
      execBody noCalls 4 [.select 9 7 8 4, .select 10 0 1 9] regs
  let finish : M Val := do
    let regs ← body
    let next ← liftM (leave EmittedProcessRt.fn4 regs (.ret (some 10)))
    match next with
    | .inl v => pure v
    | .inr (block, regs) => runBlocks noCalls 4 EmittedProcessRt.fn4 15 block regs
  (finish St.empty).map (·.1)

/-- The compiler promises that `0 - termSignal` does not overflow (`nsw`). It
    does for the smallest signal, and the answer is then poison ([IR-LEAN-POISON]). -/
private theorem negated_or_poison (termSignal : Int) :
    noWrap .sub true false 64 (.int 0) (.int termSignal) =
      .ok (.int (wrap 64 (signedSubFast 65 0 termSignal))) ∨
    noWrap .sub true false 64 (.int 0) (.int termSignal) = .error .poison := by
  have opened : noWrap .sub true false 64 (.int 0) (.int termSignal) =
      if fitsSigned 64 (signedSubFast 65 0 (asSigned 64 termSignal)) && true then
        .ok (.int (wrap 64 (signedSubFast 65 0 termSignal)))
      else .error .poison := by kernel_rfl
  rw [opened]
  cases fitsSigned 64 (signedSubFast 65 0 (asSigned 64 termSignal))
  · exact .inr rfl
  · exact .inl rfl

/-- The promise holds for every positive signal, the only ones whose negation is used. -/
private theorem negated_positive (termSignal : Int)
    (positive : intLt 0 (asSigned 64 termSignal) = true) :
    noWrap .sub true false 64 (.int 0) (.int termSignal) =
      .ok (.int (wrap 64 (signedSubFast 65 0 termSignal))) := by
  have opened : noWrap .sub true false 64 (.int 0) (.int termSignal) =
      if inSignedHalf (2 ^ 63) (signedSubFast 65 0 (asSigned 64 termSignal)) && true then
        .ok (.int (wrap 64 (signedSubFast 65 0 termSignal)))
      else .error .poison := by kernel_rfl
  have above : 0 < asSigned 64 termSignal := (intLt_iff _ _).mp positive
  have below : asSigned 64 termSignal < Int.ofNat (2 ^ 63) :=
    (wrap_range 64 (by decide) termSignal).2
  have low : Int.negOfNat (2 ^ 63) ≤ -asSigned 64 termSignal :=
    Int.le_of_lt (Int.neg_lt_neg below)
  have high : -asSigned 64 termSignal < Int.ofNat (2 ^ 63) :=
    Int.lt_trans (Int.neg_lt_neg above) (by decide)
  rw [opened, signedSubFast_eq_sub 65 0 (asSigned 64 termSignal), Int.zero_sub, inSignedHalf,
    (intLe_iff _ _).mpr low, (intLt_iff _ _).mpr high]
  rfl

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
  have rest : ∀ positive, exitStatusTail exited signaled positive exitCode termSignal fallback =
      exitStatusRest exited signaled positive exitCode termSignal fallback
        (noWrap .sub true false 64 (.int 0) (.int termSignal)) := by
    intro positive; cases signaled <;> cases positive <;> kernel_rfl
  refine Eq.trans step (Eq.trans (rest _) ?_)
  cases positive : intLt 0 (asSigned 64 termSignal) with
  | true =>
    rw [negated_positive termSignal positive]
    cases exited <;> cases signaled <;> kernel_rfl
  | false =>
    cases negated_or_poison termSignal with
    | inl known => rw [known]; cases exited <;> cases signaled <;> kernel_rfl
    | inr poison => rw [poison]; cases exited <;> cases signaled <;> kernel_rfl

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
    wrap_64_kept termSignal (Int.le_trans hneg_zero (Int.le_of_lt hpos)) hhi
  have hsig_pos : intLt 0 (asSigned 64 termSignal) = true := by
    rw [hsig_signed]; exact (intLt_iff _ _).mpr hpos
  have hneg_lt0 : -termSignal < 0 := Int.neg_lt_neg hpos
  have hzero_lt_max : (0 : Int) < Int.ofNat (2 ^ 63) := by decide
  have hneg_lo : Int.negOfNat (2 ^ 63) ≤ -termSignal := by
    have hlt : -(Int.ofNat (2 ^ 63)) < -termSignal := Int.neg_lt_neg hhi
    exact Int.le_of_lt hlt
  have hsub : wrap 64 (signedSubFast 65 0 termSignal) = -termSignal := by
    rw [signedSubFast_eq_sub, Int.zero_sub]
    exact wrap_64_kept (-termSignal) hneg_lo (Int.lt_trans hneg_lt0 hzero_lt_max)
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
  (runBlocks noCalls 4 EmittedProcessRt.fn5 16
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

/-- The rest of `osp_capture_signal_outcome` from the instruction that binds
    `dst` to `v`. The last one checks the range the function gives for its answer. -/
private def captureSignalRest (env : Env) (dst : Nat) (v : Except Fault Val) (rest : List Instr) :=
  let body : M Env := do
    let regs ← liftM (bound env dst v)
    forcePrefix 1 regs fun regs => execBody noCalls 4 rest regs
  let finish : M Val := do
    let regs ← body
    let next ← liftM (leave EmittedProcessRt.fn6 regs (.ret (some 6)))
    match next with
    | .inl v => pure v
    | .inr (block, regs) => runBlocks noCalls 4 EmittedProcessRt.fn6 15 block regs
  (finish St.empty).map (·.1)

private def captureSignalRegs (live : Bool) (termSignal : Int) : Env :=
  [(3, .int (-9223372036854775808)), (2, .int (-1)), (0, flag live), (1, .int termSignal)]

/-- What the code clamps a signal to. -/
private def clamped (termSignal : Int) : Int :=
  if intLt (asSigned 64 termSignal) (-1) then -1 else asSigned 64 termSignal

private theorem clamped_word (termSignal : Int) : wrap 64 (clamped termSignal) = clamped termSignal := by
  have range := wrap_range 64 (by decide) termSignal
  unfold clamped
  split
  · rfl
  · exact wrap_64_kept _ range.1 range.2

private theorem clamped_kept (termSignal : Int) :
    inRange 64 (-1) (-9223372036854775808) (.int (clamped termSignal)) = .ok (.int (clamped termSignal)) := by
  have low : intLe (-1) (asSigned 64 (clamped termSignal)) = true := by
    show intLe (-1) (wrap 64 (clamped termSignal)) = true
    rw [clamped_word]
    unfold clamped
    split
    · rfl
    · rename_i above
      exact (intLe_iff _ _).mpr (Int.not_lt.mp fun below => above ((intLt_iff _ _).mpr below))
  show (if (intLe (-1) (asSigned 64 (clamped termSignal)) || _) then _ else _) = _
  rw [low]
  rfl

/-- For EVERY liveness flag and arbitrary 64-bit signal value, `runSignal`
    returns `-1` on a dead handle and clamps negative signals to `-1` while
    preserving every non-negative signal (`0` for normal exit, `N` for signal `N`). -/
theorem capture_signal_exact (live : Bool) (termSignal : Int) :
    run EmittedProcessRt.«osp_capture_signal_outcome» [flag live, .int termSignal] =
      .ok (.int (if live then
        (if intLt (asSigned 64 termSignal) (-1) then -1 else asSigned 64 termSignal)
        else -1)) := by
  have step : run EmittedProcessRt.«osp_capture_signal_outcome» [flag live, .int termSignal] =
      captureSignalRest (captureSignalRegs live termSignal) 4 (binary .smax 64 (.int termSignal) (.int (-1)))
        [.select 5 0 4 2, .inRange 6 (.int 64) 5 (-1) (-9223372036854775808)] := by
    kernel_rfl
  have smaxVal : binary .smax 64 (.int termSignal) (.int (-1)) = .ok (.int (clamped termSignal)) := by
    refine Eq.trans ?_ (congrArg (Except.ok ∘ Val.int) (clamped_word termSignal))
    simp only [binary, forceInt_eq]
    kernel_rfl
  refine Eq.trans step (Eq.trans (congrArg (captureSignalRest _ 4 · _) smaxVal) ?_)
  cases live
  · kernel_rfl
  · have checked : captureSignalRest (captureSignalRegs true termSignal) 4 (.ok (.int (clamped termSignal)))
        [.select 5 0 4 2, .inRange 6 (.int 64) 5 (-1) (-9223372036854775808)] =
        captureSignalRest ((5, .int (clamped termSignal)) :: (4, .int (clamped termSignal)) :: captureSignalRegs true termSignal) 6
          (inRange 64 (-1) (-9223372036854775808) (.int (clamped termSignal))) [] := by
      kernel_rfl
    refine Eq.trans checked (Eq.trans (congrArg (captureSignalRest _ 6 · _) (clamped_kept termSignal)) ?_)
    kernel_rfl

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
    wrap_64_kept termSignal (Int.le_trans hneg_zero hnonneg) hhi
  have hnot_lt : intLt termSignal (-1) = false := by
    cases h : intLt termSignal (-1)
    · rfl
    · have hlt : termSignal < -1 := (intLt_iff _ _).mp h
      have hneg1 : (-1 : Int) < 0 := by decide
      exact False.elim (Int.lt_irrefl 0 (Int.lt_of_le_of_lt hnonneg (Int.lt_trans hlt hneg1)))
  rw [capture_signal_exact, hsigned, hnot_lt]
  rfl

end EmittedProcessStatus
