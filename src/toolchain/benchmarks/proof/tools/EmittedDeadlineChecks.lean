/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-DEADLINE] [ERR-DEADLINE] Theorems on the LLVM IR the Osprey compiler
   emits for timed fibers (`src/osprey/examples/proof/safety/deadline_poll.osp`)
   on ARC and ownership backends (for tracing GC see `EmittedDeadlineGcChecks`):
   - Structural CFG poll proof: every cycle in emitted `@spin` and
     `@__fiber_thunk_0` polls `fiber_deadline_reached` and exits on expiry,
     directly or behind the per-thread armed flag whose set branch polls.
   - Structural commit-before-cleanup proof: every path in emitted
     `@__fiber_thunk_1` calls `fiber_commit_result` strictly before any
     `osp_release` / `osp_ownership_free` cleanup or return.
   - Structural post-blocking expiry proof: emitted `@timedSpin` and
     `@timedBoxed` call `fiber_deadline_expired` immediately after
     `fiber_await` before unboxing any result.
   - Runs of the emitted LLVM IR AGAINST A STAND-IN FOR THE FIBER RUNTIME, NOT THE RUNTIME
     (`deadlineCall` in `EmittedDeadlineHarness.lean`): `fiber_deadline_reached` is a counter the
     theorem sets, `fiber_commit_result` and `fiber_deadline_expired` answer a value the theorem
     sets, `fiber_await` always answers 777 and `fiber_spawn_env_timed` only records its
     arguments. No clock exists here, so "`now < cutoff`" and "`now = cutoff`" below mean the
     answer the theorem chose for `fiber_commit_result`. Each run is on chosen values. That the
     real runtime clears the armed flag only where `fiber_deadline_reached` answers 0 is ASSUMED.
     On that stand-in (`kernel_rfl`, `axioms: none`): loop expiry sets `ctx.target = 1` (`OSP_ABORT_DEADLINE`), commit
     at `now < cutoff` builds `Success` and frees locals, tie expiry at
     `now = cutoff` frees locals (`liveHeap = 0`) and returns `0`, failure
     thunks build `Error` (`tag = 2`), post-await expiry aborts without
     unboxing and frees the handle, and `timedBoxed` forwards `(budget, thunk,
     deadline_failure)` to `fiber_spawn_env_timed`.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import EmittedDeadlineHarness

namespace EmittedDeadlineChecks
open LlvmSubset EmittedDeadlineHarness

/-! ### 1. Structural theorems on the actual compiler-emitted LLVM IR -/

-- WEAK: it only repeats the code.
theorem spin_every_cycle_polls :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«spin»]?).map
      (cycleWithoutPoll EmittedDeadlineMod.«osp_fiber_poll_armed_ptr» EmittedDeadlineMod.«fiber_deadline_reached») = some false := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem thunk_boxed_commit_precedes_cleanup :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«__fiber_thunk_1»]?).map
      (commitPrecedesCleanup EmittedDeadlineMod.«fiber_commit_result») = some true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem timed_spin_guards_await :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«timedSpin»]?).map
      (fnGuardsEveryAwait EmittedDeadlineMod.«fiber_await»
        EmittedDeadlineMod.«fiber_deadline_expired») = some true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem timed_boxed_guards_await :
    (EmittedDeadlineMod.module.funcs[EmittedDeadlineMod.«timedBoxed»]?).map
      (fnGuardsEveryAwait EmittedDeadlineMod.«fiber_await»
        EmittedDeadlineMod.«fiber_deadline_expired») = some true := by
  kernel_rfl

/-! ### 2. Operational proofs on the actual emitted LLVM IR (`axioms: none`) -/

-- WEAK: it only checks picked inputs.
/-- `@spin(1)` polls 4 times (3 ticks + expiry) and writes `ctx.target = 1` (`OSP_ABORT_DEADLINE`). -/
theorem spin_polls_and_aborts_with_target_1 :
    runSpin 1 3 = some (0, 1, 4, 0) := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- `@spin(0)` finishes immediately before the deadline with `ctx.target = 0`. -/
theorem spin_zero_completes_without_abort :
    runSpin 0 3 = some (0, 0, 1, 0) := by
  kernel_rfl

-- WEAK: it only repeats the code.
/-- On an untimed thread `@spin(0)` skips the clock call (`0` polls) and never
    raises the deadline abort, even with no ticks left. -/
theorem spin_unarmed_skips_clock_call :
    runSpinUnarmed 0 = some (0, 0, 0, 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `@__fiber_thunk_0` exits cleanly on loop deadline expiry with `0` and `liveHeap = 0`. -/
theorem thunk_spin_expires_cleanly :
    runThunkSpin 2 = some (0, 3, 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `@__fiber_thunk_1` commits before releasing `Box`, returning `Success { value: 42 }` (`tag = 0`, `liveHeap = 1`). -/
theorem thunk_boxed_commits_before_release :
    runThunkBoxed 41 1 = some (true, 42, 0, 1, 1) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `@__fiber_thunk_1` at a deadline tie (`commit = 0`) frees `Box` (`liveHeap = 0`) and returns `0`. -/
theorem thunk_boxed_tie_expires_and_frees_box :
    runThunkBoxed 41 0 = some (false, 0, -1, 1, 0) := by
  kernel_rfl

/-- `@__fiber_deadline_0` constructs `Error { message: DeadlineExceeded }` (`tag = 2`). -/
theorem deadline_failure_0_builds_failure :
    runDeadlineFailure EmittedDeadlineMod.«__fiber_deadline_0» = some 2 := by
  kernel_rfl

/-- `@__fiber_deadline_1` constructs `Error { message: DeadlineExceeded }` (`tag = 2`). -/
theorem deadline_failure_1_builds_failure :
    runDeadlineFailure EmittedDeadlineMod.«__fiber_deadline_1» = some 2 := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Post-await expiry in `@timedSpin` sets `ctx.target = 1`, frees the fiber handle, and never returns `777`. -/
theorem timed_spin_post_await_expired_aborts_and_frees_handle :
    runTimedSpin 10 1 =
      some (0, 1, 10, Int.ofNat EmittedDeadlineMod.«__fiber_thunk_0»,
        Int.ofNat EmittedDeadlineMod.«__fiber_deadline_0», 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Non-expired `@timedSpin` keeps `ctx.target = 0`, frees the fiber handle, and returns the awaited value `777`. -/
theorem timed_spin_post_await_ok_returns_result :
    runTimedSpin 10 0 =
      some (777, 0, 10, Int.ofNat EmittedDeadlineMod.«__fiber_thunk_0»,
        Int.ofNat EmittedDeadlineMod.«__fiber_deadline_0», 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `@timedBoxed` converts and forwards `budget = 5000`, `@__fiber_thunk_1`, and `@__fiber_deadline_1`. -/
theorem timed_boxed_forwards_budget_and_failure_thunk :
    runTimedBoxed 5000 41 0 =
      some (777, 0, 5000, Int.ofNat EmittedDeadlineMod.«__fiber_thunk_1»,
        Int.ofNat EmittedDeadlineMod.«__fiber_deadline_1», 1) := by
  kernel_rfl

end EmittedDeadlineChecks
