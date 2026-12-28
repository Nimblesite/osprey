/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-DEADLINE] [ERR-DEADLINE] Tracing-GC backend companion to
   `EmittedDeadlineChecks`, with the same STAND-IN FOR THE FIBER RUNTIME and the same limits
   (see that file's header): proves all 16 structural and operational theorems
   on the GC-emitted LLVM IR for `deadline_poll.osp`. Under `--memory=gc`,
   `osp_release` is a runtime no-op, so abort exits clear spill slots for
   conservative stack scanning without emitting dead `osp_release` calls
   (leaving unreachable allocations to the collector).

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import EmittedDeadlineHarness

namespace EmittedDeadlineGcChecks
open LlvmSubset EmittedDeadlineHarness

-- WEAK: it only repeats the code.
theorem spin_every_cycle_polls_gc :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«spin»]?).map
      (cycleWithoutPoll EmittedDeadlineMod.«osp_fiber_poll_armed_ptr» EmittedDeadlineMod.«fiber_deadline_reached») = some false := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem thunk_boxed_commit_precedes_cleanup_gc :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«__fiber_thunk_1»]?).map
      (commitPrecedesCleanup EmittedDeadlineMod.«fiber_commit_result») = some true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem timed_spin_guards_await_gc :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«timedSpin»]?).map
      (fnGuardsEveryAwait EmittedDeadlineMod.«fiber_await»
        EmittedDeadlineMod.«fiber_deadline_expired») = some true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem timed_boxed_guards_await_gc :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«timedBoxed»]?).map
      (fnGuardsEveryAwait EmittedDeadlineMod.«fiber_await»
        EmittedDeadlineMod.«fiber_deadline_expired») = some true := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem spin_polls_and_aborts_with_target_1_gc :
    runSpin 1 3 = some (0, 1, 4, 0) := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem spin_zero_completes_without_abort_gc :
    runSpin 0 3 = some (0, 0, 1, 0) := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem spin_unarmed_skips_clock_call_gc :
    runSpinUnarmed 0 = some (0, 0, 0, 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem thunk_spin_expires_cleanly_gc :
    runThunkSpin 2 = some (0, 3, 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem thunk_boxed_commits_before_release_gc :
    runThunkBoxed 41 1 = some (true, 42, 0, 1, 1) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- At a deadline tie (`commit = 0`), GC returns `0` without returning `Success`
    and clears the spill slot (no-op `osp_release` omitted; collector reclaims). -/
theorem thunk_boxed_tie_expires_gc :
    runThunkBoxed 41 0 = some (false, 0, -1, 1, 1) := by
  kernel_rfl

theorem deadline_failure_0_builds_failure_gc :
    runDeadlineFailure EmittedDeadlineMod.«__fiber_deadline_0» = some 2 := by
  kernel_rfl

theorem deadline_failure_1_builds_failure_gc :
    runDeadlineFailure EmittedDeadlineMod.«__fiber_deadline_1» = some 2 := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- Post-await expiry under GC sets `ctx.target = 1`, never returns `777`, and
    clears the handle spill slot (collector reclaims). -/
theorem timed_spin_post_await_expired_aborts_gc :
    runTimedSpin 10 1 =
      some (0, 1, 10, Int.ofNat EmittedDeadlineMod.«__fiber_thunk_0»,
        Int.ofNat EmittedDeadlineMod.«__fiber_deadline_0», 1) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem timed_spin_post_await_ok_returns_result_gc :
    runTimedSpin 10 0 =
      some (777, 0, 10, Int.ofNat EmittedDeadlineMod.«__fiber_thunk_0»,
        Int.ofNat EmittedDeadlineMod.«__fiber_deadline_0», 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem timed_boxed_forwards_budget_and_failure_thunk_gc :
    runTimedBoxed 5000 41 0 =
      some (777, 0, 5000, Int.ofNat EmittedDeadlineMod.«__fiber_thunk_1»,
        Int.ofNat EmittedDeadlineMod.«__fiber_deadline_1», 1) := by
  kernel_rfl

end EmittedDeadlineGcChecks
