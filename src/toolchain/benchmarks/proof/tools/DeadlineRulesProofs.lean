/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import deadline_rules
/-!
[ERR-DEADLINE] [CANCEL-FINALLY] What a deadline may end, over every order of work.

A piece of work is any nesting and any order of three things: a place where the runtime asks whether the deadline has passed,
a commit of the result, and a `finally` clause around more work. `run` takes the runtime's steps through it with the
generated rules, and the clock answers as it likes at each look. A place knows from where it stands in the work whether it
is inside a `finally`: the rules only have a number that goes up and down.

Stated, for work nested less than 2^31 deep, which is what the runtime's counter holds:
- `finally_runs_to_its_end`: a deadline never ends anything inside a `finally`, however deep and whatever ran before.
- `committed_result_stays`: after a commit, a deadline ends nothing.
- `late_work_ends`: anywhere else, a deadline that the clock says is past ends the work at the next place that asks.
- `finally_is_closed_again`: once a piece of work is over, as many clauses are open as before it.
- `late_result_is_refused`: once a deadline has ended any of the work, no commit is accepted, in a `finally` or outside.
- `ended_stays_ended`: once a deadline has ended any of the work, the next place outside a `finally` is told so too, whatever the clock says by then.
- `never_without_a_deadline`: work that has no deadline is never ended.

Not covered: that the runtime takes these steps in this order. `run` is written by hand from `fiber_poll.h`,
`fiber_runtime.c` and `fiber_channels.h`.
-/
namespace runtime.DeadlineRulesProofs
open runtime.DeadlineRules

/-- Work that a fiber does. -/
inductive Work
  | nothing
  | asks
  | commits
  | next (first second : Work)
  | inFinally (body : Work)

/-- How deep its `finally` clauses are nested. -/
def Work.depth : Work → Nat
  | .next first second => max first.depth second.depth
  | .inFinally body => body.depth + 1
  | _ => 0

/-- What the runtime keeps for a fiber, and how many times it has looked at the clock. -/
structure Fiber where
  timed : Bool
  committed : Bool
  expired : Bool
  shields : Int64
  looks : Nat

/-- One place that asked: where it stands, and what it was told. -/
structure Answer where
  inside : Bool
  committed : Bool
  past : Bool
  over : Bool

/-- The runtime's question, with `clock n` the answer to the `n`th look at the clock. -/
def ask (clock : Nat → Bool) (f : Fiber) : Bool × Fiber :=
  let may := canExpire f.timed f.committed f.shields
  let over := isOver may f.expired (asksClock may f.expired && clock f.looks)
  (over, { f with expired := f.expired || over, looks := f.looks + 1 })

/-- The runtime's steps through some work, and what each place that asks was told. -/
def run (clock : Nat → Bool) (inside : Bool) : Work → Fiber → List Answer × Fiber
  | .nothing, f => ([], f)
  | .asks, f => ([⟨inside, f.committed, clock f.looks, (ask clock f).1⟩], (ask clock f).2)
  | .commits, f =>
    let asked := ask clock f
    ([⟨inside, f.committed, clock f.looks, asked.1⟩], { asked.2 with committed := f.committed || acceptsResult f.expired asked.1 })
  | .next first second, f =>
    let one := run clock inside first f
    let two := run clock inside second one.2
    (one.1 ++ two.1, two.2)
  | .inFinally body, f =>
    let ran := run clock true body { f with shields := shieldsAfterEnter f.shields }
    (ran.1, { ran.2 with shields := shieldsAfterLeave ran.2.shields })

/-- A fiber as it starts. -/
def fresh (timed : Bool) : Fiber := ⟨timed, false, false, 0, 0⟩

/-- If this is false, a fiber that has run one `finally` can never be ended by its deadline again, or is ended inside its next one. -/
theorem finally_is_closed_again (clock : Nat → Bool) (inside : Bool) (work : Work) :
    ∀ f, (run clock inside work f).2.shields = f.shields := by
  induction work generalizing inside with
  | nothing | asks | commits => intro f; rfl
  | next first second one two => intro f; exact (two inside _).trans (one inside f)
  | inFinally body ih =>
    intro f
    show shieldsAfterLeave (run clock true body _).2.shields = _
    rw [ih]
    show f.shields + 1 - 1 = f.shields
    exact Int64.add_sub_cancel _ _

theorem timed_stays (clock : Nat → Bool) (inside : Bool) (work : Work) :
    ∀ f, (run clock inside work f).2.timed = f.timed := by
  induction work generalizing inside with
  | nothing | asks | commits => intro f; rfl
  | next first second one two => intro f; exact (two inside _).trans (one inside f)
  | inFinally body ih => intro f; exact ih true _

/-- The counter is `depth`, and `inside` says whether that is more than none. -/
def Counts (f : Fiber) (inside : Bool) (depth : Nat) : Prop :=
  f.shields = Int64.ofNat depth ∧ (inside = true ↔ 0 < depth)

theorem count_is_zero {depth : Nat} (small : depth < 2 ^ 31) : (Int64.ofNat depth == 0) = true ↔ depth = 0 := by
  rw [beq_iff_eq, ← Int64.toInt_inj, Int64.toInt_ofNat_of_lt (by omega)]
  exact Int.natCast_eq_zero

theorem one_more (depth : Nat) : shieldsAfterEnter (Int64.ofNat depth) = Int64.ofNat (depth + 1) :=
  (Int64.ofNat_add depth 1).symm

/-- What each answer has to be, from where its place stands. -/
def Right (timed : Bool) (a : Answer) : Prop :=
  (a.over = true → a.inside = false ∧ a.committed = false ∧ timed = true) ∧
  (a.inside = false → a.committed = false → timed = true → a.past = true → a.over = true)

theorem ask_is_right (clock : Nat → Bool) {f : Fiber} {inside : Bool} {depth : Nat} (counts : Counts f inside depth)
    (small : depth < 2 ^ 31) : Right f.timed ⟨inside, f.committed, clock f.looks, (ask clock f).1⟩ := by
  have zero := count_is_zero small
  rw [← counts.1] at zero
  have stands : (f.shields == 0) = !inside := by
    cases inside with
    | false => exact zero.mpr (Nat.eq_zero_of_not_pos fun more => absurd (counts.2.mpr more) (by decide))
    | true => exact Bool.eq_false_iff.mpr fun none => absurd (zero.mp none) (Nat.ne_of_gt (counts.2.mp rfl))
  simp only [Right, ask, isOver, asksClock, canExpire, stands]
  cases f.timed <;> cases f.committed <;> cases inside <;> cases f.expired <;> cases clock f.looks <;> decide

/-- Every place in the work gets the right answer. -/
theorem all_right (clock : Nat → Bool) (work : Work) : ∀ (inside : Bool) (depth : Nat) (f : Fiber),
    Counts f inside depth → depth + work.depth < 2 ^ 31 → ∀ a ∈ (run clock inside work f).1, Right f.timed a := by
  induction work with
  | nothing => intro _ _ _ _ _ a found; cases found
  | asks | commits =>
    intro inside depth f counts small a found
    cases List.mem_singleton.mp found
    exact ask_is_right clock counts (by omega)
  | next first second one two =>
    intro inside depth f counts small a found
    simp only [Work.depth] at small
    rcases List.mem_append.mp found with early | late
    · exact one inside depth f counts (by omega) a early
    · have := two inside depth (run clock inside first f).2 ⟨(finally_is_closed_again ..).trans counts.1, counts.2⟩ (by omega) a late
      rwa [timed_stays] at this
  | inFinally body ih =>
    intro inside depth f counts small a found
    simp only [Work.depth] at small
    exact ih true (depth + 1) { f with shields := shieldsAfterEnter f.shields }
      ⟨by show shieldsAfterEnter f.shields = _; rw [counts.1, one_more], by simp⟩ (by omega) a found

theorem fresh_is_right (clock : Nat → Bool) (timed : Bool) (work : Work) (small : work.depth < 2 ^ 31) :
    ∀ a ∈ (run clock false work (fresh timed)).1, Right timed a :=
  all_right clock work false 0 (fresh timed) ⟨rfl, by decide⟩ (by omega)

/-- If this is false, a deadline stops a cleanup halfway: a lock stays held, a file stays open, a message is left in its channel. -/
theorem finally_runs_to_its_end (clock : Nat → Bool) (timed : Bool) (work : Work) (small : work.depth < 2 ^ 31)
    {a : Answer} (asked : a ∈ (run clock false work (fresh timed)).1) (inside : a.inside = true) : a.over = false :=
  Bool.eq_false_iff.mpr fun over => absurd ((fresh_is_right clock timed work small a asked).1 over).1 (by rw [inside]; decide)

/-- If this is false, a caller that was handed a result is told afterwards that the deadline passed. -/
theorem committed_result_stays (clock : Nat → Bool) (timed : Bool) (work : Work) (small : work.depth < 2 ^ 31)
    {a : Answer} (asked : a ∈ (run clock false work (fresh timed)).1) (committed : a.committed = true) : a.over = false :=
  Bool.eq_false_iff.mpr fun over => absurd ((fresh_is_right clock timed work small a asked).1 over).2.1 (by rw [committed]; decide)

/-- If this is false, a program that set no deadline has its work ended by one. -/
theorem never_without_a_deadline (clock : Nat → Bool) (work : Work) (small : work.depth < 2 ^ 31)
    {a : Answer} (asked : a ∈ (run clock false work (fresh false)).1) : a.over = false :=
  Bool.eq_false_iff.mpr fun over => absurd ((fresh_is_right clock false work small a asked).1 over).2.2 (by decide)

/-- If this is false, a loop in a fiber runs on after its deadline and the caller waits for ever. -/
theorem late_work_ends (clock : Nat → Bool) (work : Work) (small : work.depth < 2 ^ 31)
    {a : Answer} (asked : a ∈ (run clock false work (fresh true)).1) (outside : a.inside = false)
    (open' : a.committed = false) (past : a.past = true) : a.over = true :=
  (fresh_is_right clock true work small a asked).2 outside open' rfl past

/-- No result is accepted from work that a deadline has ended. -/
def Honest (f : Fiber) : Prop := f.committed = true → f.expired = false

/-- Work leaves an honest fiber honest, does not forget an end, and marks each one. -/
theorem ends_are_kept (clock : Nat → Bool) (work : Work) : ∀ (inside : Bool) (f : Fiber), Honest f →
    Honest (run clock inside work f).2 ∧ (f.expired = true → (run clock inside work f).2.expired = true) ∧
    ∀ a ∈ (run clock inside work f).1, a.over = true → (run clock inside work f).2.expired = true := by
  induction work with
  | nothing => intro _ f honest; exact ⟨honest, id, fun _ found => nomatch found⟩
  | asks | commits =>
    intro inside f honest
    refine ⟨?_, ?_, fun a found over => ?_⟩
    · revert honest
      simp only [Honest, run, ask, isOver, asksClock, canExpire, acceptsResult]
      cases f.timed <;> cases f.committed <;> cases f.expired <;> cases f.shields == 0 <;> cases clock f.looks <;> decide
    · intro expired; simp only [run, ask, expired, Bool.true_or]
    · cases List.mem_singleton.mp found
      simp only [run, ask] at over ⊢
      rw [over, Bool.or_true]
  | next first second one two =>
    intro inside f honest
    have before := one inside f honest
    have after := two inside _ before.1
    exact ⟨after.1, fun expired => after.2.1 (before.2.1 expired), fun a found over =>
      (List.mem_append.mp found).elim (fun early => after.2.1 (before.2.2 a early over)) fun late => after.2.2 a late over⟩
  | inFinally body ih =>
    intro inside f honest
    exact ih true { f with shields := shieldsAfterEnter f.shields } honest

/-- If this is false, a caller gets a result from work that was cut off in the middle. -/
theorem late_result_is_refused (clock : Nat → Bool) (timed : Bool) (work : Work)
    {a : Answer} (asked : a ∈ (run clock false work (fresh timed)).1) (over : a.over = true) :
    (run clock false work (fresh timed)).2.committed = false := by
  have kept := ends_are_kept clock work false (fresh timed) (fun no => nomatch no)
  exact Bool.eq_false_iff.mpr fun committed => absurd (kept.2.2 a asked over) (by rw [kept.1 committed]; decide)

/-- If this is false, work that was told to stop is told a moment later to go on, for instance because the clock went back. -/
theorem ended_stays_ended (clock later : Nat → Bool) (timed : Bool) (work : Work) (small : work.depth < 2 ^ 31)
    {a : Answer} (asked : a ∈ (run clock false work (fresh timed)).1) (over : a.over = true) :
    (ask later (run clock false work (fresh timed)).2).1 = true := by
  have kept := ends_are_kept clock work false (fresh timed) (fun no => nomatch no)
  have open' := late_result_is_refused clock timed work asked over
  have closed := finally_is_closed_again clock false work (fresh timed)
  have deadline := timed_stays clock false work (fresh timed)
  have has : timed = true := ((fresh_is_right clock timed work small a asked).1 over).2.2
  simp only [ask, kept.2.2 a asked over, open', closed, deadline]
  rw [has]
  rfl

/-- Entering and leaving a `finally` block always restores the exact shield count, for any count.
    If this is false: leaving a `finally` block leaves the shield count off by one, so a fiber either never expires
    again or expires inside its next `finally` block. -/
theorem shields_roundtrip (shields : Int64) :
    shieldsAfterLeave (shieldsAfterEnter shields) = shields ∧
      shieldsAfterEnter (shieldsAfterLeave shields) = shields := by
  exact ⟨Int64.add_sub_cancel shields 1, Int64.sub_add_cancel shields 1⟩

/-- Entering a `finally` block from an expirable state shields the fiber from expiry.
    If this is false: a deadline can still interrupt cleanup inside a `finally` block. -/
theorem enter_finally_shields (timed committed : Bool) (shields : Int64)
    (can : canExpire timed committed shields = true) :
    canExpire timed committed (shieldsAfterEnter shields) = false := by
  unfold canExpire shieldsAfterEnter at *
  simp only [Bool.and_eq_true, beq_iff_eq] at can
  rcases can with ⟨⟨ht, hc⟩, hs⟩
  rw [ht, hc, hs]
  decide

/-- The runtime reads the clock if and only if the clock's answer can change whether the deadline ends the work.
    If this is false: the runtime skips reading the clock when a deadline could end the work, or reads the clock
    after expiry is already settled. -/
theorem asks_clock_iff_clock_matters (mayExpire expired : Bool) :
    asksClock mayExpire expired = true ↔ isOver mayExpire expired true ≠ isOver mayExpire expired false := by
  cases mayExpire <;> cases expired <;> decide

/-- Skipping the clock read when `asksClock` says no gives the exact same expiry decision as reading it, and work
    that the deadline ends never has its result accepted.
    If this is false: skipping the clock read changes whether work stops, or a caller receives a result from work
    that was cut off by its deadline. -/
theorem skipping_clock_agrees_and_rejects_expired (mayExpire expired clockPast : Bool) :
    isOver mayExpire expired clockPast = isOver mayExpire expired (asksClock mayExpire expired && clockPast) ∧
      acceptsResult expired (isOver mayExpire expired clockPast) = (!expired && !(mayExpire && clockPast)) := by
  cases mayExpire <;> cases expired <;> cases clockPast <;> decide

end runtime.DeadlineRulesProofs
