/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: it holds only steps of proofs, and no proof that two agents have signed stands on them
   ([PROOF-GUARD-SIGNED]). -/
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

/-- A result is refused exactly when the time was found to be up before or the deadline ends the work now. -/
theorem refused_iff (timed : Bool) (may was late : Prop) [Decidable may] [Decidable was] [Decidable late] :
    (if (!timed || !(decide was || (decide may && (decide was || decide late)))) = true then 1 else 0 : Int) =
      if timed = true ∧ (was ∨ (may ∧ late)) then 0 else 1 := by
  cases timed <;> by_cases may <;> by_cases was <;> by_cases late <;> simp [*]

section
variable {Clock : Type} {call : Op → Clock → Fiber → Option (Int × Fiber)} {past : Clock → Int → Bool}
  (steps : ∀ op clock f, call op clock f = some (said past op clock f, stepped past op clock f))
include steps

/-- What any calls leave of a fiber, said with their own answers. -/
theorem after_history (events : List (Op × Clock)) : ∀ f, f.armed = oneIf (f.timed && !f.committed && isOpen f.shields) →
    ∃ heard g, history call events f = some (heard, g) ∧ g.timed = f.timed ∧ g.cutoff = f.cutoff ∧
      g.shields % ((2 ^ 64 : Nat) : Int) = (f.shields + opened events) % ((2 ^ 64 : Nat) : Int) ∧
      (g.expired = true ↔ WasLate f heard) ∧
      (f.timed = true → (g.committed = true ↔ f.committed = true ∨ (Op.commit, 1) ∈ heard)) ∧
      g.armed = oneIf (g.timed && !g.committed && isOpen g.shields) := by
  induction events with
  | nil => intro f armed; exact ⟨[], f, rfl, rfl, rfl, congrArg (· % _) (Int.add_zero _).symm, by simp [WasLate], by simp, armed⟩
  | cons event rest ih =>
    intro f armed
    obtain ⟨op, clock⟩ := event
    have kept : (stepped past op clock f).armed = oneIf ((stepped past op clock f).timed && !(stepped past op clock f).committed
        && isOpen (stepped past op clock f).shields) := by
      cases op with
      | enter | leave => rfl
      | poll | ended => exact armed
      | commit =>
        simp only [stepped, armed]
        cases f.timed <;> cases accepts past clock f <;> cases f.committed <;> rfl
    obtain ⟨heard, g, ran, timed, cutoff, shields, expired, committed, on⟩ := ih _ kept
    refine ⟨(op, said past op clock f) :: heard, g, by rw [history, steps]; show Option.map _ _ = _; rw [ran]; rfl, ?_, ?_, ?_, ?_, ?_, on⟩
    · rw [timed]; cases op <;> rfl
    · rw [cutoff]; cases op <;> rfl
    · have moves (by' : Int) : (moved f.shields by' + opened rest) % ((2 ^ 64 : Nat) : Int)
          = (f.shields + (opened rest + by')) % ((2 ^ 64 : Nat) : Int) := by
        rw [Int.add_emod, moved_word, ← Int.add_emod, Int.add_assoc, Int.add_comm by']
      cases op with
      | enter => exact shields.trans (moves 1)
      | leave => exact shields.trans (moves (-1))
      | poll | ended | commit => exact shields
    · rw [expired]
      cases op with
      | enter | leave | ended => simp [WasLate, stepped, shielded]
      | poll => cases ends : over past clock f <;> simp [WasLate, stepped, said, oneIf, ends]
      | commit =>
        cases ends : over past clock f <;> cases t : f.timed <;> cases e : f.expired <;>
          first
          | (simp [over, t] at ends; done)
          | simp [WasLate, stepped, said, accepts, oneIf, ends, t, e]
    · intro t
      have t' : (stepped past op clock f).timed = true := by cases op <;> exact t
      rw [committed t']
      cases op with
      | enter | leave | poll | ended => simp [stepped, shielded]
      | commit => cases took : accepts past clock f <;> simp [stepped, said, oneIf, t, took]

/-- What the three questions answer after any calls, and when compiled code polls. -/
theorem exact_after (events : List (Op × Clock)) (f : Fiber) (now : Clock) (late : Prop) [Decidable late]
    (is : past now f.cutoff = true ↔ late) :
    ∃ heard g, history call events (shielded f f.shields) = some (heard, g) ∧
      Exact f events heard late (fun op => (call op now g).map (·.1)) g.armed := by
  obtain ⟨heard, g, ran, timed, cutoff, shields, expired, committed, on⟩ := after_history steps events (shielded f f.shields) rfl
  refine ⟨heard, g, ran, ?_⟩
  have may : (g.timed && !g.committed && isOpen g.shields) = decide (MayEnd f events heard) := by
    rw [Bool.eq_iff_iff, decide_eq_true_iff, timed, isOpen_iff, shields]
    cases t : f.timed with
    | false => simp [MayEnd, shielded, t]
    | true =>
      have open' : (!g.committed) = true ↔ f.committed = false ∧ (Op.commit, 1) ∉ heard := by
        rw [Bool.not_eq_true', ← Bool.not_eq_true, committed t, not_or, Bool.not_eq_true]; exact Iff.rfl
      rw [Bool.and_eq_true, Bool.and_eq_true, open', decide_eq_true_iff]
      simp only [MayEnd, shielded, t, true_and, and_assoc]
  have was : g.expired = decide (WasLate f heard) := by
    rw [Bool.eq_iff_iff, decide_eq_true_iff]; exact expired
  have up : past now g.cutoff = decide late := by
    rw [Bool.eq_iff_iff, decide_eq_true_iff, cutoff]; exact is
  refine ⟨?_, ?_, ?_, ?_⟩
  · simp only [steps, said, over, may, was, up, Option.map_some, oneIf, Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_eq]
  · simp only [steps, said, may, was, Option.map_some, oneIf, Bool.and_eq_true, decide_eq_true_eq]
  · simp only [steps, said, accepts, over, may, was, up, Option.map_some, oneIf]
    rw [timed]
    exact congrArg some (refused_iff f.timed _ _ _)
  · rw [on, may]; simp only [oneIf, decide_eq_true_eq]
end

end FiberDeadline
