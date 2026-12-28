/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-DEADLINE-RELEASE] [ERR-DEADLINE] [CANCEL-FINALLY]
   What a deadline may end on Windows, for every fiber, every order of calls and every answer of the clock.

   `EmittedWindowsFiber` is generated on every run by scripts/proof/deadline-release-ir-lean.sh: the IR that the release
   build's own command for `bin/fiber_runtime.o` makes for Windows of `fiber_continue_as` (it begins a fiber),
   `fiber_shield_enter`, `fiber_shield_leave`, `fiber_deadline_reached` (a poll), `fiber_deadline_expired` and
   `fiber_commit_result`. The theorem runs those functions one after the other, as `history` says, so it is about what they
   do together and not about one condition of one of them. A clock that fails, stands still or goes back is included.

   ASSUMED, not checked: `LlvmSubset`, the description of what each LLVM instruction does, and `ir_lean`, the translator.
   One thread touches its fiber during a call, and a thread-local global is that thread's cell. The aliasing rules that
   clang's `!tbaa` claims of this C. `QueryPerformanceCounter` writes the caller's counter and nothing else, and answers 0
   only when it fails.
   NOT COVERED: the cutoff itself: nothing here says that a budget of 10 ms ends after 10 ms, since
   `fiber_deadline_from_budget` uses a compare-and-swap that `LlvmSubset` does not have. The waits, which have IR of their own.
   Several fibers on one thread, where `enter_fiber(caller)` hands the thread back to the fiber that waited, and one fiber
   on several threads, as when a coroutine arm runs on a thread of its own. The machine code: this is the IR of
   the clang 21 that builds the release, before clang turns it into machine code, and a build with `CC=gcc` never has it. -/
import WindowsDeadlineSteps
open LlvmSubset FiberDeadline
namespace WindowsDeadline

/-- For any fiber and any calls after it began, exactly what the next one answers. A poll says that the deadline ends the work
    if and only if the fiber has a deadline, no result was accepted, no `finally` is open, and the time is up now or was found
    to be up before. A clock that cannot be read counts as late. A result is refused exactly when the time was found to be up
    before or the deadline ends the work now. Compiled code polls exactly while a deadline can still end the work. On a thread
    that runs no fiber nothing ends, every result is accepted, and no memory changes.

    If this is false, a loop runs on after its deadline and its caller waits for ever; or a fiber that still has time is cut
    off; or a caller gets a result from work that was cut off in the middle, or is told that an accepted one came too late; or a
    deadline stops a cleanup halfway, so that a lock stays held; or the main program is ended by a deadline that nobody set. -/
theorem deadline_ends_exactly_the_late_work (f : Fiber) (events : List (Op × Clock)) (now : Clock) (armed : Int) :
    ((started f).bind (history call events)).map (fun (heard, g) =>
      decide (Exact f events heard (¬now.early f.cutoff) (fun op => (call op now g).map (·.1)) g.armed)) = some true ∧
    (run (clockCall now) (code .poll) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) ∧
    (run (clockCall now) (code .ended) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) ∧
    (run (clockCall now) (code .commit) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 1, (outsideMemory armed).mem) ∧
    (run (clockCall now) (code .enter) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) ∧
    (run (clockCall now) (code .leave) [] (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · obtain ⟨heard, g, ran, holds⟩ := FiberDeadline.exact_after steps events f now (¬now.early f.cutoff)
      ⟨fun up early => absurd up (by rw [early_is_not_past early]; decide), late_is_past⟩
    rw [started_step]
    show (history call events (shielded f f.shields)).map _ = _
    rw [ran]
    exact congrArg some (decide_eq_true holds)
  all_goals kernel_rfl

end WindowsDeadline
