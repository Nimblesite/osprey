import FiberDeadline
/-! [IR-LEAN-DEADLINE-RELEASE] What follows for any order of calls once each call does what `stepped` and `said` say. `steps` is
that premise: `LinuxDeadlineSteps.lean` and `WindowsDeadlineSteps.lean` prove it of the IR of their release. None of this is a
proof of Osprey by itself. -/
open LlvmSubset
namespace FiberDeadline

/-- Whether a word is 0, as the code finds out. -/
def isZero (bits : Nat) (word : Int) : Bool := intEq (asSigned bits word) 0

/-- A word is 0 exactly when the number it stands for has nothing in its bits. -/
theorem isZero_iff {bits : Nat} (some' : 2 ≤ bits) (same : ∀ word, asSigned bits word = wrap bits word) (word : Int) :
    isZero bits word = decide (word % ((2 ^ bits : Nat) : Int) = 0) := by
  have half : (0 : Int) < ((2 ^ (bits - 1) : Nat) : Int) := Int.ofNat_lt.mpr (Nat.two_pow_pos _)
  have high := Int.emod_lt_of_pos word (Int.ofNat_lt.mpr (Nat.two_pow_pos bits))
  rw [Bool.eq_iff_iff, decide_eq_true_iff, isZero, intEq_iff, same, wrap_opened bits some']
  generalize word % ((2 ^ bits : Nat) : Int) = held at *
  split
  · exact Iff.rfl
  · rename_i big
    constructor
    · intro none'
      exact absurd (Int.eq_of_sub_eq_zero none') (Int.ne_of_lt high)
    · intro none'
      exact absurd (none' ▸ half) big

/-- Whether no `finally` is open, as the code finds out. -/
def isOpen (shields : Int) : Bool := isZero 64 shields

theorem isOpen_iff (shields : Int) : isOpen shields = decide (shields % ((2 ^ 64 : Nat) : Int) = 0) :=
  isZero_iff (by decide) (fun _ => rfl) shields

/-- The number of open `finally` clauses after one more or one less, a word as the code leaves it. -/
def moved (shields by' : Int) : Int := wrap 64 (signedAddFast 65 shields by')

def shielded (f : Fiber) (shields : Int) : Fiber :=
  { f with shields, armed := oneIf (f.timed && !f.committed && isOpen shields) }

theorem moved_word (shields by' : Int) :
    moved shields by' % ((2 ^ 64 : Nat) : Int) = (shields + by') % ((2 ^ 64 : Nat) : Int) := by
  rw [moved, signedAddFast_eq_add, wrap_eq_bmod 64 (by decide)]
  exact Int.bmod_emod

/-- An unsigned word is never above the greatest one. -/
theorem word_le (word : Int) : intLe (unsigned 64 word) 18446744073709551615 = true :=
  (intLe_iff _ _).mpr (Int.le_of_lt_add_one (Int.emod_lt_of_pos word (by decide)))

section
variable {Clock : Type} (past : Clock → Int → Bool)

/-- The deadline ends the fiber's work now. -/
def over (clock : Clock) (f : Fiber) : Bool :=
  f.timed && !f.committed && isOpen f.shields && (f.expired || past clock f.cutoff)

/-- A result is accepted unless the deadline has ended any of the fiber's work, now or before. -/
def accepts (clock : Clock) (f : Fiber) : Bool := !f.timed || !(f.expired || over past clock f)

/-- What a call leaves, and what it answers. -/
def stepped (op : Op) (clock : Clock) (f : Fiber) : Fiber :=
  match op with
  | .enter => shielded f (moved f.shields 1)
  | .leave => shielded f (moved f.shields (-1))
  | .poll => { f with expired := f.expired || over past clock f }
  | .ended => f
  | .commit => { f with committed := f.committed || (f.timed && accepts past clock f), expired := f.expired || over past clock f,
                        armed := if f.timed && accepts past clock f then 0 else f.armed }

def said (op : Op) (clock : Clock) (f : Fiber) : Int :=
  match op with
  | .enter | .leave => 0
  | .poll => oneIf (over past clock f)
  | .ended => oneIf (f.timed && !f.committed && isOpen f.shields && f.expired)
  | .commit => oneIf (accepts past clock f)

end

section
variable {Clock : Type} {call : Op → Clock → Fiber → Option (Int × Fiber)} {past : Clock → Int → Bool}
  (steps : ∀ op clock f, call op clock f = some (said past op clock f, stepped past op clock f))
include steps

/-- What holds of a fiber and is kept steps by each of some calls holds after them, and the code never faults on the way. -/
theorem kept (Holds : Fiber → Prop) (events : List (Op × Clock)) (step : ∀ e ∈ events, ∀ f, Holds f → Holds (stepped past e.1 e.2 f)) :
    ∀ f, Holds f → ∃ g, history call events f = some g ∧ Holds g := by
  induction events with
  | nil => intro f holds; exact ⟨f, rfl, holds⟩
  | cons event rest ih =>
    intro f holds
    obtain ⟨op, clock⟩ := event
    obtain ⟨g, ran, holds⟩ := ih (fun e found => step e (List.mem_cons_of_mem _ found)) _ (step _ List.mem_cons_self f holds)
    exact ⟨g, by rw [history, steps]; exact ran, holds⟩

theorem answer_of {Holds : Fiber → Prop} {events : List (Op × Clock)} {f : Fiber} {op : Op} {clock : Clock} {answer : Int}
    (ran : ∃ g, history call events f = some g ∧ Holds g) (says : ∀ g, Holds g → said past op clock g = answer) :
    answerAfter call events op clock f = some answer := by
  obtain ⟨g, ran, holds⟩ := ran
  rw [answerAfter, ran]
  show (call op clock g).map (·.1) = _
  rw [steps, ← says g holds]; rfl

/-- The counter holds, as a word, the clauses open before and those the calls opened. -/
theorem counted (events : List (Op × Clock)) : ∀ f g, history call events f = some g →
    g.shields % ((2 ^ 64 : Nat) : Int) = (f.shields + opened events) % ((2 ^ 64 : Nat) : Int) := by
  induction events with
  | nil => intro f g ran; cases ran; exact congrArg (· % _) (Int.add_zero _).symm
  | cons event rest ih =>
    intro f g ran
    obtain ⟨op, clock⟩ := event
    rw [history, steps] at ran
    have later := ih _ g ran
    have moves (by' : Int) : (moved f.shields by' + opened rest) % ((2 ^ 64 : Nat) : Int)
        = (f.shields + (opened rest + by')) % ((2 ^ 64 : Nat) : Int) := by
      rw [Int.add_emod, moved_word, ← Int.add_emod, Int.add_assoc, Int.add_comm by']
    cases op with
    | enter => exact later.trans (moves 1)
    | leave => exact later.trans (moves (-1))
    | poll | ended | commit => exact later

theorem ran_with {Holds : Fiber → Prop} {events : List (Op × Clock)} {f : Fiber}
    (ran : ∃ g, history call events f = some g ∧ Holds g) :
    ∃ g, history call events f = some g ∧ (Holds g ∧ isOpen g.shields = decide ((f.shields + opened events) % ((2 ^ 64 : Nat) : Int) = 0)) := by
  obtain ⟨g, ran, holds⟩ := ran
  exact ⟨g, ran, holds, by rw [isOpen_iff, counted steps events f g ran]⟩

/-- A poll that says the deadline has passed leaves a fiber that has one, has no accepted result, and is marked. -/
theorem reached {clock : Clock} {f g : Fiber} (yes : call .poll clock f = some (1, g)) :
    g.timed = true ∧ g.committed = false ∧ g.expired = true ∧ isOpen g.shields = true := by
  rw [steps] at yes
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  simp only [said, stepped, Option.some.injEq, Prod.mk.injEq] at yes
  obtain ⟨says, rfl⟩ := yes
  have ends : over past clock ⟨t, c, e, sh, cut, armed⟩ = true := by
    cases h : over past clock ⟨t, c, e, sh, cut, armed⟩ with
    | true => rfl
    | false => rw [h] at says; exact absurd says (by decide)
  refine ⟨?_, ?_, by simp only [ends, Bool.or_true], ?_⟩ <;>
    (simp only [over, Bool.and_eq_true] at ends; simp_all)

theorem ended_is_kept (events : List (Op × Clock)) (f : Fiber)
    (ended : f.timed = true ∧ f.committed = false ∧ f.expired = true) :
    ∃ g, history call events f = some g ∧ (g.timed = true ∧ g.committed = false ∧ g.expired = true) := by
  refine kept steps _ events (fun e _ f holds => ?_) f ended
  obtain ⟨op, clock⟩ := e
  obtain ⟨t, c, e, sh, cut, armed⟩ := f
  obtain ⟨rfl, rfl, rfl⟩ := holds
  cases op <;> exact ⟨rfl, rfl, rfl⟩


theorem late_result_is_refused (f g : Fiber) (clock : Clock) (yes : call .poll clock f = some (1, g))
    (events : List (Op × Clock)) (now : Clock) : answerAfter call events .commit now g = some 0 := by
  have ended := reached steps yes
  refine answer_of steps (ended_is_kept steps events g ⟨ended.1, ended.2.1, ended.2.2.1⟩) fun h holds => ?_
  simp only [said, accepts, holds.1, holds.2.2, Bool.true_or]; rfl

theorem ended_stays_ended (f g : Fiber) (clock : Clock) (yes : call .poll clock f = some (1, g))
    (events : List (Op × Clock)) (closed : opened events = 0) (now : Clock) :
    answerAfter call events .poll now g = some 1 ∧ answerAfter call events .ended now g = some 1 := by
  have ended := reached steps yes
  have ran := ran_with steps (ended_is_kept steps events g ⟨ended.1, ended.2.1, ended.2.2.1⟩)
  rw [closed, Int.add_zero, ← isOpen_iff, ended.2.2.2] at ran
  constructor <;> refine answer_of steps ran fun h holds => ?_
  · simp only [said, over, holds.1.1, holds.1.2.1, holds.1.2.2, holds.2]; rfl
  · simp only [said, holds.1.1, holds.1.2.1, holds.1.2.2, holds.2]; rfl

theorem accepted_result_stays (f g : Fiber) (clock : Clock) (yes : call .commit clock f = some (1, g))
    (events : List (Op × Clock)) (now : Clock) :
    answerAfter call events .poll now g = some 0 ∧ answerAfter call events .ended now g = some 0 ∧
      answerAfter call events .commit now g = some 1 := by
  have start : g.timed = false ∨ (g.committed = true ∧ g.expired = false) := by
    rw [steps] at yes
    simp only [said, stepped, Option.some.injEq, Prod.mk.injEq] at yes
    obtain ⟨says, rfl⟩ := yes
    cases accepted : accepts past clock f with
    | false => rw [accepted] at says; exact absurd says (by decide)
    | true =>
      cases timed : f.timed with
      | false => exact .inl rfl
      | true =>
        simp only [accepts, timed, Bool.not_true, Bool.false_or, Bool.not_eq_true'] at accepted
        exact .inr ⟨by simp, accepted⟩
  have ran := kept steps (fun g => g.timed = false ∨ (g.committed = true ∧ g.expired = false)) events (fun e _ f holds => by
    obtain ⟨op, clock⟩ := e
    obtain ⟨t, c, e, sh, cut, armed⟩ := f
    rcases holds with rfl | ⟨rfl, rfl⟩
    · cases op <;> exact .inl rfl
    · cases op <;> cases t <;> first | exact .inl rfl | exact .inr ⟨rfl, rfl⟩) g start
  refine ⟨?_, ?_, ?_⟩ <;> refine answer_of steps ran fun h holds => ?_ <;>
    rcases holds with timed | ⟨committed, expired⟩ <;> simp [said, over, accepts, oneIf, *]

theorem finally_is_never_ended (f : Fiber) (outside : f.shields = 0) (events : List (Op × Clock))
    (inside : 0 < opened events) (small : opened events < ((2 ^ 64 : Nat) : Int)) (now : Clock) :
    answerAfter call events .poll now f = some 0 ∧ answerAfter call events .ended now f = some 0 := by
  have ran := ran_with steps (kept steps (fun _ => True) events (fun _ _ _ _ => trivial) f trivial)
  have shut : decide ((f.shields + opened events) % ((2 ^ 64 : Nat) : Int) = 0) = false := by
    apply decide_eq_false
    rw [outside, Int.zero_add, Int.emod_eq_of_lt (Int.le_of_lt inside) small]
    exact Int.ne_of_gt inside
  rw [shut] at ran
  constructor <;> refine answer_of steps ran fun h holds => ?_ <;> simp [said, over, oneIf, holds.2]

theorem late_work_ends (f : Fiber) (timed : f.timed = true) (open' : f.committed = false) (outside : f.shields = 0)
    (events : List (Op × Clock)) (none' : ∀ e ∈ events, e.1 ≠ .commit) (closed : opened events = 0)
    (now : Clock) (late : past now f.cutoff = true) : answerAfter call events .poll now f = some 1 := by
  have ran := ran_with steps (kept steps (fun g => g.timed = true ∧ g.committed = false ∧ g.cutoff = f.cutoff) events
    (fun e found g holds => by
      obtain ⟨op, clock⟩ := e
      cases op with
      | commit => exact absurd rfl (none' _ found)
      | enter | leave | poll | ended => exact holds) f ⟨timed, open', rfl⟩)
  rw [closed, outside] at ran
  refine answer_of steps ran fun h holds => ?_
  have is : past now h.cutoff = true := by
    rw [holds.1.2.2]; exact late
  simp only [said, over, holds.1.1, holds.1.2.1, is, Bool.or_true, Bool.and_true, Bool.not_false]
  rw [holds.2]; rfl

theorem never_ended_early (f : Fiber) (fresh : f.expired = false) (events : List (Op × Clock))
    (early : ∀ e ∈ events, past e.2 f.cutoff = false) (now : Clock) (still : past now f.cutoff = false) :
    answerAfter call events .poll now f = some 0 ∧ answerAfter call events .ended now f = some 0 ∧
      answerAfter call events .commit now f = some 1 := by
  have ran := kept steps (fun g => g.expired = false ∧ g.cutoff = f.cutoff) events (fun e found g holds => by
    obtain ⟨op, clock⟩ := e
    have calm := early _ found
    rw [← holds.2] at calm
    cases op with
    | enter | leave | ended => exact holds
    | poll | commit => exact ⟨by simp [stepped, over, holds.1, calm], holds.2⟩) f ⟨fresh, rfl⟩
  refine ⟨?_, ?_, ?_⟩ <;> refine answer_of steps ran fun h holds => ?_ <;>
    (have calm := still; rw [← holds.2] at calm; simp [said, over, accepts, oneIf, holds.1, calm])

/-- Compiled code skips the poll of a fiber that the poll would have ended. -/
def losesPoll (call : Op → Clock → Fiber → Option (Int × Fiber)) (now : Clock) (f : Fiber) : Bool :=
  f.armed == 0 && (call .poll now f).map (·.1) != some 0

/-- The flag says that a poll can end the fiber, if one can. -/
def Armed (f : Fiber) : Prop := f.armed = 0 → (f.timed && !f.committed && isOpen f.shields) = false

omit steps in
theorem shielded_armed (f : Fiber) (shields : Int) : Armed (shielded f shields) := by
  simp only [Armed, shielded]
  cases (f.timed && !f.committed && isOpen shields) with
  | false => intro _; rfl
  | true => intro none'; exact absurd none' (by decide)

theorem skipped_poll_loses_nothing (f : Fiber) (events : List (Op × Clock)) (now : Clock) :
    (history call events (shielded f f.shields)).map (losesPoll call now) = some false := by
  obtain ⟨h, ran, holds⟩ := kept steps Armed events (fun e _ f holds => by
    obtain ⟨op, clock⟩ := e
    cases op with
    | enter | leave => exact shielded_armed _ _
    | poll | ended => exact holds
    | commit =>
      simp only [Armed, stepped]
      cases took : (f.timed && accepts past clock f) with
      | false => simpa [Armed] using holds
      | true => intro _; simp) _ (shielded_armed f f.shields)
  rw [ran]
  show some (h.armed == 0 && (call .poll now h).map (·.1) != some 0) = _
  rw [steps]
  cases off : h.armed == 0 with
  | false => rfl
  | true => simp only [said, over, holds (eq_of_beq off)]; rfl
end

end FiberDeadline
