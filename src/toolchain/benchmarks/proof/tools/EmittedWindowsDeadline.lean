/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-DEADLINE-RELEASE] [ERR-DEADLINE] [CANCEL-FINALLY]
   What a deadline may end on Windows, for every fiber, every order of calls and every answer of the clock.

   `EmittedWindowsFiber` is generated on every run by scripts/proof/deadline-release-ir-lean.sh: the IR that the release
   build's own command for `bin/fiber_runtime.o` makes for Windows of `fiber_continue_as` (it begins a fiber),
   `fiber_shield_enter`, `fiber_shield_leave`, `fiber_deadline_reached` (a poll), `fiber_deadline_expired` and
   `fiber_commit_result`. Each theorem runs those
   functions one after the other, as `history` says, so it is about what they do together and not about one condition of
   one of them. A clock that fails, stands still or goes back is included.

   ASSUMED, not checked: `LlvmSubset`, the description of what each LLVM instruction does, and `ir_lean`, the translator.
   One thread touches its fiber during a call, and a thread-local global is that thread's cell. The aliasing rules that
   clang's `!tbaa` claims of this C. `QueryPerformanceCounter` writes the caller's counter and nothing else, and answers 0
   only when it fails.
   NOT COVERED: the cutoff itself: nothing here says that a budget of 10 ms ends after 10 ms, since
   `fiber_deadline_from_budget` uses a compare-and-swap that `LlvmSubset` does not have. The waits, which have IR of their own.
   Several fibers on one thread, where `enter_fiber(caller)` hands the thread back to the fiber that waited, and one fiber
   on several threads, as when a coroutine arm runs on a thread of its own. What Windows users run today: that build uses
   GCC, and this is clang 21's IR of the same command. -/
import WindowsDeadlineSteps
open LlvmSubset FiberDeadline
namespace WindowsDeadline

/-- If this is false, a caller gets a result from work that its deadline cut off in the middle.

    Given yes: src/toolchain/compiler/runtime/fiber_poll.h#fiber_deadline_reached (the case it speaks of: the poll said that the time is up) -/
theorem late_result_is_refused (f g : Fiber) (clock : Clock) (yes : call .poll clock f = some (1, g))
    (events : List (Op × Clock)) (now : Clock) : answerAfter call events .commit now g = some 0 :=
  FiberDeadline.late_result_is_refused steps f g clock yes events now

/-- If this is false, work that was told to stop is told a moment later to go on, for instance because the clock went back.

    Given yes: src/toolchain/compiler/runtime/fiber_poll.h#fiber_deadline_reached (the case it speaks of: the poll said that the time is up)
    Given closed: src/toolchain/crates/osprey-codegen/src/effects/deadline.rs#shielded (each `finally` that begins also ends, and a poll inside one is `finally_is_never_ended`) -/
theorem ended_stays_ended (f g : Fiber) (clock : Clock) (yes : call .poll clock f = some (1, g))
    (events : List (Op × Clock)) (closed : opened events = 0) (now : Clock) :
    answerAfter call events .poll now g = some 1 ∧ answerAfter call events .ended now g = some 1 :=
  FiberDeadline.ended_stays_ended steps f g clock yes events closed now

/-- If this is false, a caller that was handed a result is told afterwards that the deadline passed.

    Given yes: src/toolchain/compiler/runtime/fiber_runtime.c#fiber_commit_result (the case it speaks of: the commit was accepted) -/
theorem accepted_result_stays (f g : Fiber) (clock : Clock) (yes : call .commit clock f = some (1, g))
    (events : List (Op × Clock)) (now : Clock) :
    answerAfter call events .poll now g = some 0 ∧ answerAfter call events .ended now g = some 0 ∧
      answerAfter call events .commit now g = some 1 :=
  FiberDeadline.accepted_result_stays steps f g clock yes events now

/-- If this is false, a deadline stops a cleanup halfway: a lock stays held, a file stays open, a message is left in its
    channel.

    Given outside: src/toolchain/compiler/runtime/fiber_runtime.c#fiber_new (a fiber starts with every field that it does not name at 0)
    Given inside: src/toolchain/compiler/runtime/fiber_poll.h#fiber_shield_enter (the case it speaks of: a `finally` is open)
    Given small: src/toolchain/compiler/runtime/fiber_poll.h#fiber_shield_enter (it counts in 64 bits, one call for each open clause, and each open clause has a stack frame in a 64-bit address space) -/
theorem finally_is_never_ended (f : Fiber) (outside : f.shields = 0) (events : List (Op × Clock))
    (inside : 0 < opened events) (small : opened events < ((2 ^ 64 : Nat) : Int)) (now : Clock) :
    answerAfter call events .poll now f = some 0 ∧ answerAfter call events .ended now f = some 0 :=
  FiberDeadline.finally_is_never_ended steps f outside events inside small now

/-- If this is false, a loop in a fiber runs on after its deadline and the caller waits for ever. A clock that cannot be
    read counts as late.

    Given timed: src/toolchain/compiler/runtime/fiber_runtime.c#fiber_start (it sets `timed` when the spawn has a deadline)
    Given open': src/toolchain/compiler/runtime/fiber_runtime.c#fiber_new (a fiber starts with every field that it does not name at 0)
    Given outside: src/toolchain/compiler/runtime/fiber_runtime.c#fiber_new (the same)
    Given none': src/toolchain/crates/osprey-codegen/src/effects/deadline.rs#emit_timed_thunk_body (it commits after the body has returned)
    Given closed: src/toolchain/crates/osprey-codegen/src/effects/deadline.rs#shielded (each `finally` that begins also ends, and a poll inside one is `finally_is_never_ended`)
    Given late: src/toolchain/compiler/runtime/fiber_deadline.h#fiber_ticks_now (the case it speaks of: the other one is `never_ended_early`) -/
theorem late_work_ends (f : Fiber) (timed : f.timed = true) (open' : f.committed = false) (outside : f.shields = 0)
    (events : List (Op × Clock)) (none' : ∀ e ∈ events, e.1 ≠ .commit) (closed : opened events = 0)
    (now : Clock) (late : ¬now.early f.cutoff) : answerAfter call events .poll now f = some 1 :=
  FiberDeadline.late_work_ends steps f timed open' outside events none' closed now (late_is_past late)

/-- If this is false, a fiber that still has time is cut off, or its result is thrown away.

    Given fresh: src/toolchain/compiler/runtime/fiber_runtime.c#fiber_new (a fiber starts with every field that it does not name at 0)
    Given early: src/toolchain/compiler/runtime/fiber_deadline.h#fiber_ticks_now (the case it speaks of: no call has read a time past the cutoff, and a later one is `late_work_ends`)
    Given still: src/toolchain/compiler/runtime/fiber_deadline.h#fiber_ticks_now (the same) -/
theorem never_ended_early (f : Fiber) (fresh : f.expired = false) (events : List (Op × Clock))
    (early : ∀ e ∈ events, e.2.early f.cutoff) (now : Clock) (still : now.early f.cutoff) :
    answerAfter call events .poll now f = some 0 ∧ answerAfter call events .ended now f = some 0 ∧
      answerAfter call events .commit now f = some 1 :=
  FiberDeadline.never_ended_early steps f fresh events (fun e found => early_is_not_past (early e found)) now (early_is_not_past still)

/-- If this is false, compiled code skips the poll that would have ended a fiber, and its loop runs on for ever: it polls
    only while `osp_fiber_poll_armed` is set. -/
theorem skipped_poll_loses_nothing (f : Fiber) (events : List (Op × Clock)) (now : Clock) :
    ((started f).bind (history call events)).map (losesPoll call now) = some false := by
  rw [started_step]
  exact FiberDeadline.skipped_poll_loses_nothing steps f events now

/-- If this is false, the main program is ended by a deadline that nobody set, or crashes on a fiber that is not there. -/
theorem outside_a_fiber_nothing_ends (armed : Int) (clock : Clock) :
    (run (clockCall clock) (code .poll) [] (outsideMemory armed)).map (·.1) = .ok (.int 0) ∧
    (run (clockCall clock) (code .ended) [] (outsideMemory armed)).map (·.1) = .ok (.int 0) ∧
    (run (clockCall clock) (code .commit) [] (outsideMemory armed)).map (·.1) = .ok (.int 1) ∧
    (run (clockCall clock) (code .enter) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) ∧
    (run (clockCall clock) (code .leave) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) := by
  refine ⟨?_, ?_, ?_, ?_, ?_⟩ <;> kernel_rfl

end WindowsDeadline
