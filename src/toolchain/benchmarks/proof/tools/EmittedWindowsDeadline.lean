/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-DEADLINE-WINDOWS] [ERR-DEADLINE] [CANCEL-FINALLY]
   What a deadline may end on Windows, for every fiber, every order of calls and every answer of the clock.

   `EmittedWindowsFiber` is generated on every run by scripts/proof/deadline-windows-ir-lean.sh: the IR that the release
   build's own command for `bin/fiber_runtime.o` makes for Windows of `fiber_shield_enter`, `fiber_shield_leave`,
   `fiber_deadline_reached` (a poll), `fiber_deadline_expired` and `fiber_commit_result`. Each theorem runs those
   functions one after the other, as `history` says, so it is about what they do together and not about one condition of
   one of them. A clock that fails, stands still or goes back is included.

   ASSUMED, not checked: `LlvmSubset`, the description of what each LLVM instruction does, and `ir_lean`, the translator.
   One thread touches its fiber during a call, and a thread-local global is that thread's cell. The aliasing rules that
   clang's `!tbaa` claims of this C. `QueryPerformanceCounter` writes the caller's counter and nothing else, and answers 0
   only when it fails. A `finally` nests less than 2^32 deep, stated where it matters.
   NOT COVERED: the cutoff itself, since `fiber_deadline_from_budget` uses a compare-and-swap that `LlvmSubset` does not
   have, so nothing here says that a budget of 10 ms ends after 10 ms. The waits, which have IR of their own. What Windows
   users run today: that build uses GCC, and this is clang 21's IR of the same command. -/
import WindowsDeadlineSteps
open LlvmSubset
namespace WindowsDeadline

/-! ### Words -/

/-- A word is 0 exactly when the number it stands for has nothing in its lowest 32 bits. -/
theorem isOpen_iff (shields : Int) : isOpen shields = decide (shields % ((2 ^ 32 : Nat) : Int) = 0) := by
  rw [Bool.eq_iff_iff, decide_eq_true_iff, isOpen, intEq_iff]
  show wrap 32 shields = 0 ↔ _
  rw [wrap_opened 32 (by decide)]
  have high := Int.emod_lt_of_pos shields (show (0 : Int) < ((2 ^ 32 : Nat) : Int) by decide)
  generalize shields % ((2 ^ 32 : Nat) : Int) = word at *
  split
  · exact Iff.rfl
  · rename_i big
    constructor
    · intro none'
      exact absurd (Int.eq_of_sub_eq_zero none') (Int.ne_of_lt high)
    · intro none'
      exact absurd (none' ▸ (by decide : (0 : Int) < ((2 ^ (32 - 1) : Nat) : Int))) big

theorem failed_iff (clock : Clock) : failed clock = decide (clock.answer % ((2 ^ 32 : Nat) : Int) = 0) := isOpen_iff clock.answer

theorem atCutoff_iff (clock : Clock) (cutoff : Int) :
    atCutoff clock cutoff = decide (cutoff % ((2 ^ 64 : Nat) : Int) ≤ clock.count % ((2 ^ 64 : Nat) : Int)) :=
  Bool.eq_iff_iff.mpr ((intLe_iff _ _).trans decide_eq_true_iff.symm)

theorem moved_word (shields by' : Int) :
    moved shields by' % ((2 ^ 32 : Nat) : Int) = (shields + by') % ((2 ^ 32 : Nat) : Int) := by
  rw [moved, signedAddFast_eq_add, wrap_eq_bmod 32 (by decide)]
  exact Int.bmod_emod

theorem early_is_not_past {clock : Clock} {cutoff : Int} (early : clock.early cutoff) : past clock cutoff = false := by
  rw [past, failed_iff, atCutoff_iff, decide_eq_false early.1, decide_eq_false (Int.not_le.mpr early.2)]; rfl

theorem late_is_past {clock : Clock} {cutoff : Int} (late : ¬clock.early cutoff) : past clock cutoff = true := by
  rw [past, failed_iff, atCutoff_iff, Bool.or_eq_true, decide_eq_true_iff, decide_eq_true_iff]
  by_cases unread : clock.answer % ((2 ^ 32 : Nat) : Int) = 0
  · exact .inl unread
  · exact .inr (Int.not_lt.mp fun before => late ⟨unread, before⟩)

/-! ### One call, and any number -/

/-- What a call leaves, and what it answers. -/
def stepped (op : Op) (clock : Clock) (f : Fiber) : Fiber :=
  match op with
  | .enter => shielded f (moved f.shields 1)
  | .leave => shielded f (moved f.shields (-1))
  | .poll => { f with expired := f.expired || over clock f }
  | .ended => f
  | .commit => { f with committed := f.committed || (f.timed && accepts clock f), expired := f.expired || over clock f,
                        armed := if f.timed && accepts clock f then 0 else f.armed }

def said (op : Op) (clock : Clock) (f : Fiber) : Int :=
  match op with
  | .enter | .leave => 0
  | .poll => flag (over clock f)
  | .ended => flag (f.timed && !f.committed && isOpen f.shields && f.expired)
  | .commit => flag (accepts clock f)

theorem call_step (op : Op) (clock : Clock) (f : Fiber) : call op clock f = some (said op clock f, stepped op clock f) := by
  cases op with
  | enter => exact enter_step clock f
  | leave => exact leave_step clock f
  | poll => exact poll_step clock f
  | ended => exact ended_step clock f
  | commit => exact commit_step clock f

/-- What holds of a fiber and is kept by each of some calls holds after them, and the code never faults on the way. -/
theorem kept (Holds : Fiber → Prop) (events : List (Op × Clock)) (step : ∀ e ∈ events, ∀ f, Holds f → Holds (stepped e.1 e.2 f)) :
    ∀ f, Holds f → ∃ g, history events f = some g ∧ Holds g := by
  induction events with
  | nil => intro f holds; exact ⟨f, rfl, holds⟩
  | cons event rest ih =>
    intro f holds
    obtain ⟨op, clock⟩ := event
    obtain ⟨g, ran, holds⟩ := ih (fun e found => step e (List.mem_cons_of_mem _ found)) _ (step _ List.mem_cons_self f holds)
    exact ⟨g, by rw [history, call_step]; exact ran, holds⟩

theorem answer_of {Holds : Fiber → Prop} {events : List (Op × Clock)} {f : Fiber} {op : Op} {clock : Clock} {answer : Int}
    (ran : ∃ g, history events f = some g ∧ Holds g) (says : ∀ g, Holds g → said op clock g = answer) :
    answerAfter events op clock f = some answer := by
  obtain ⟨g, ran, holds⟩ := ran
  rw [answerAfter, ran]
  show (call op clock g).map (·.1) = _
  rw [call_step, ← says g holds]; rfl

/-- The counter holds, as a word, the clauses open before and those the calls opened. -/
theorem counted (events : List (Op × Clock)) : ∀ f g, history events f = some g →
    g.shields % ((2 ^ 32 : Nat) : Int) = (f.shields + opened events) % ((2 ^ 32 : Nat) : Int) := by
  induction events with
  | nil => intro f g ran; cases ran; exact congrArg (· % _) (Int.add_zero _).symm
  | cons event rest ih =>
    intro f g ran
    obtain ⟨op, clock⟩ := event
    rw [history, call_step] at ran
    have later := ih _ g ran
    have moves (by' : Int) : (moved f.shields by' + opened rest) % ((2 ^ 32 : Nat) : Int)
        = (f.shields + (opened rest + by')) % ((2 ^ 32 : Nat) : Int) := by
      rw [Int.add_emod, moved_word, ← Int.add_emod, Int.add_assoc, Int.add_comm by']
    cases op with
    | enter => exact later.trans (moves 1)
    | leave => exact later.trans (moves (-1))
    | poll | ended | commit => exact later

theorem ran_with {Holds : Fiber → Prop} {events : List (Op × Clock)} {f : Fiber}
    (ran : ∃ g, history events f = some g ∧ Holds g) :
    ∃ g, history events f = some g ∧ (Holds g ∧ isOpen g.shields = decide ((f.shields + opened events) % ((2 ^ 32 : Nat) : Int) = 0)) := by
  obtain ⟨g, ran, holds⟩ := ran
  exact ⟨g, ran, holds, by rw [isOpen_iff, counted events f g ran]⟩

/-- A poll that says the deadline has passed leaves a fiber that has one, has no accepted result, and is marked. -/
theorem reached {clock : Clock} {f g : Fiber} (yes : call .poll clock f = some (1, g)) :
    g.timed = true ∧ g.committed = false ∧ g.expired = true ∧ isOpen g.shields = true := by
  rw [call_step] at yes
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  simp only [said, stepped, Option.some.injEq, Prod.mk.injEq] at yes
  obtain ⟨says, rfl⟩ := yes
  have ends : over clock ⟨t, c, e, sh, cut, armed⟩ = true := by
    cases h : over clock ⟨t, c, e, sh, cut, armed⟩ with
    | true => rfl
    | false => rw [h] at says; exact absurd says (by decide)
  refine ⟨?_, ?_, by simp only [ends, Bool.or_true], ?_⟩ <;>
    (simp only [over, Bool.and_eq_true] at ends; simp_all)

theorem ended_is_kept (events : List (Op × Clock)) (f : Fiber)
    (ended : f.timed = true ∧ f.committed = false ∧ f.expired = true) :
    ∃ g, history events f = some g ∧ (g.timed = true ∧ g.committed = false ∧ g.expired = true) := by
  refine kept _ events (fun e _ f holds => ?_) f ended
  obtain ⟨op, clock⟩ := e
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  obtain ⟨rfl, rfl, rfl⟩ := holds
  cases op <;> exact ⟨rfl, rfl, rfl⟩

/-! ### What holds of the shipped code -/

/-- If this is false, a caller gets a result from work that its deadline cut off in the middle. -/
theorem late_result_is_refused (f g : Fiber) (clock : Clock) (yes : call .poll clock f = some (1, g))
    (events : List (Op × Clock)) (now : Clock) : answerAfter events .commit now g = some 0 := by
  have ended := reached yes
  refine answer_of (ended_is_kept events g ⟨ended.1, ended.2.1, ended.2.2.1⟩) fun h holds => ?_
  simp only [said, accepts, holds.1, holds.2.2, Bool.true_or]; rfl

/-- If this is false, work that was told to stop is told a moment later to go on, for instance because the clock went back. -/
theorem ended_stays_ended (f g : Fiber) (clock : Clock) (yes : call .poll clock f = some (1, g))
    (events : List (Op × Clock)) (closed : opened events = 0) (now : Clock) :
    answerAfter events .poll now g = some 1 ∧ answerAfter events .ended now g = some 1 := by
  have ended := reached yes
  have ran := ran_with (ended_is_kept events g ⟨ended.1, ended.2.1, ended.2.2.1⟩)
  rw [closed, Int.add_zero, ← isOpen_iff, ended.2.2.2] at ran
  constructor <;> refine answer_of ran fun h holds => ?_
  · simp only [said, over, holds.1.1, holds.1.2.1, holds.1.2.2, holds.2]; rfl
  · simp only [said, holds.1.1, holds.1.2.1, holds.1.2.2, holds.2]; rfl

/-- If this is false, a caller that was handed a result is told afterwards that the deadline passed. -/
theorem accepted_result_stays (f g : Fiber) (clock : Clock) (yes : call .commit clock f = some (1, g))
    (events : List (Op × Clock)) (now : Clock) :
    answerAfter events .poll now g = some 0 ∧ answerAfter events .ended now g = some 0 ∧
      answerAfter events .commit now g = some 1 := by
  have start : g.timed = false ∨ (g.committed = true ∧ g.expired = false) := by
    rw [call_step] at yes
    simp only [said, stepped, Option.some.injEq, Prod.mk.injEq] at yes
    obtain ⟨says, rfl⟩ := yes
    cases accepted : accepts clock f with
    | false => rw [accepted] at says; exact absurd says (by decide)
    | true =>
      cases timed : f.timed with
      | false => exact .inl rfl
      | true =>
        simp only [accepts, timed, Bool.not_true, Bool.false_or, Bool.not_eq_true'] at accepted
        exact .inr ⟨by simp, accepted⟩
  have ran := kept (fun g => g.timed = false ∨ (g.committed = true ∧ g.expired = false)) events (fun e _ f holds => by
    obtain ⟨op, clock⟩ := e
    obtain ⟨t, c, e, sh, cut, armed⟩ := f
    rcases holds with rfl | ⟨rfl, rfl⟩
    · cases op <;> exact .inl rfl
    · cases op <;> cases t <;> first | exact .inl rfl | exact .inr ⟨rfl, rfl⟩) g start
  refine ⟨?_, ?_, ?_⟩ <;> refine answer_of ran fun h holds => ?_ <;>
    rcases holds with timed | ⟨committed, expired⟩ <;> simp [said, over, accepts, flag, *]

/-- If this is false, a deadline stops a cleanup halfway: a lock stays held, a file stays open, a message is left in its
    channel. -/
theorem finally_is_never_ended (f : Fiber) (outside : f.shields = 0) (events : List (Op × Clock))
    (inside : 0 < opened events) (small : opened events < ((2 ^ 32 : Nat) : Int)) (now : Clock) :
    answerAfter events .poll now f = some 0 ∧ answerAfter events .ended now f = some 0 := by
  have ran := ran_with (kept (fun _ => True) events (fun _ _ _ _ => trivial) f trivial)
  have shut : decide ((f.shields + opened events) % ((2 ^ 32 : Nat) : Int) = 0) = false := by
    apply decide_eq_false
    rw [outside, Int.zero_add, Int.emod_eq_of_lt (Int.le_of_lt inside) small]
    exact Int.ne_of_gt inside
  rw [shut] at ran
  constructor <;> refine answer_of ran fun h holds => ?_ <;> simp [said, over, flag, holds.2]

/-- If this is false, a loop in a fiber runs on after its deadline and the caller waits for ever. A clock that cannot be
    read counts as late. -/
theorem late_work_ends (f : Fiber) (timed : f.timed = true) (open' : f.committed = false) (outside : f.shields = 0)
    (events : List (Op × Clock)) (none' : ∀ e ∈ events, e.1 ≠ .commit) (closed : opened events = 0)
    (now : Clock) (late : ¬now.early f.cutoff) : answerAfter events .poll now f = some 1 := by
  have ran := ran_with (kept (fun g => g.timed = true ∧ g.committed = false ∧ g.cutoff = f.cutoff) events
    (fun e found g holds => by
      obtain ⟨op, clock⟩ := e
      cases op with
      | commit => exact absurd rfl (none' _ found)
      | enter | leave | poll | ended => exact holds) f ⟨timed, open', rfl⟩)
  rw [closed, outside] at ran
  refine answer_of ran fun h holds => ?_
  have is : past now h.cutoff = true := by
    rw [holds.1.2.2]; exact late_is_past late
  simp only [said, over, holds.1.1, holds.1.2.1, is, Bool.or_true, Bool.and_true, Bool.not_false]
  rw [holds.2]; rfl

/-- If this is false, a fiber that still has time is cut off, or its result is thrown away. -/
theorem never_ended_early (f : Fiber) (fresh : f.expired = false) (events : List (Op × Clock))
    (early : ∀ e ∈ events, e.2.early f.cutoff) (now : Clock) (still : now.early f.cutoff) :
    answerAfter events .poll now f = some 0 ∧ answerAfter events .ended now f = some 0 ∧
      answerAfter events .commit now f = some 1 := by
  have ran := kept (fun g => g.expired = false ∧ g.cutoff = f.cutoff) events (fun e found g holds => by
    obtain ⟨op, clock⟩ := e
    have calm := early_is_not_past (early _ found)
    rw [← holds.2] at calm
    cases op with
    | enter | leave | ended => exact holds
    | poll | commit => exact ⟨by simp [stepped, over, holds.1, calm], holds.2⟩) f ⟨fresh, rfl⟩
  refine ⟨?_, ?_, ?_⟩ <;> refine answer_of ran fun h holds => ?_ <;>
    (have calm := early_is_not_past still; rw [← holds.2] at calm; simp [said, over, accepts, flag, holds.1, calm])

/-- If this is false, compiled code skips the poll that would have ended a fiber, and its loop runs on for ever: it polls
    only while `osp_fiber_poll_armed` is set. -/
theorem skipped_poll_loses_nothing (f g h : Fiber) (op : Op) (moves : op = .enter ∨ op = .leave) (clock : Clock) (answer : Int)
    (began : call op clock f = some (answer, g)) (events : List (Op × Clock)) (ran : history events g = some h)
    (off : h.armed = 0) (now : Clock) : (call .poll now h).map (·.1) = some 0 := by
  have start : g.armed = 0 → (g.timed && !g.committed && isOpen g.shields) = false := by
    rw [call_step] at began
    simp only [Option.some.injEq, Prod.mk.injEq] at began
    obtain ⟨_, rfl⟩ := began
    rcases moves with rfl | rfl <;> simp only [stepped, shielded] <;> intro none' <;>
      (cases can : (f.timed && !f.committed && isOpen _) with
       | false => rfl
       | true => rw [can] at none'; exact absurd none' (by decide))
  obtain ⟨h', ran', holds⟩ := kept (fun g => g.armed = 0 → (g.timed && !g.committed && isOpen g.shields) = false) events
    (fun e _ f holds => by
      obtain ⟨op, clock⟩ := e
      cases op with
      | enter | leave =>
        simp only [stepped, shielded]; intro none'
        cases can : (f.timed && !f.committed && isOpen _) with
        | false => rfl
        | true => rw [can] at none'; exact absurd none' (by decide)
      | poll | ended => exact holds
      | commit =>
        simp only [stepped]
        cases took : (f.timed && accepts clock f) with
        | false => simpa using holds
        | true => intro _; simp) g start
  rw [ran] at ran'
  cases ran'
  rw [call_step]
  simp only [said, over, holds off]; rfl

/-! ### Work that no fiber does -/

/-- Memory on a thread that runs no fiber: `thread_fiber` is null. -/
def outsideMemory (armed : Int) : St :=
  { St.empty with mem := [⟨true, false, 1, 0, [(0, .int armed)], .global, 1, false, [(0, 1)]⟩,
    ⟨true, false, 8, 0, [(0, .int 0)], .global, 1, false, [(0, 8)]⟩] }

/-- If this is false, the main program is ended by a deadline that nobody set, or crashes on a fiber that is not there. -/
theorem outside_a_fiber_nothing_ends (armed : Int) (clock : Clock) :
    (run .poll clock (outsideMemory armed)).map (·.1) = .ok (.int 0) ∧
    (run .ended clock (outsideMemory armed)).map (·.1) = .ok (.int 0) ∧
    (run .commit clock (outsideMemory armed)).map (·.1) = .ok (.int 1) ∧
    (run .enter clock (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) ∧
    (run .leave clock (outsideMemory armed)).map (fun r => (r.1, r.2.mem.take 2)) = .ok (.int 0, (outsideMemory armed).mem) := by
  refine ⟨?_, ?_, ?_, ?_, ?_⟩ <;> kernel_rfl

end WindowsDeadline
