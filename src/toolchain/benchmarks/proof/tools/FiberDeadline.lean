/- [ERR-MODEL-SEVEN-DEADLINE] Code that can run for ever is not algebraic, and a
   fiber whose deadline has passed stops within a bound all the same.

   Part one is the definition. A computation with algebraic effects is a
   well-founded tree: it returns, or it performs an operation and continues in
   one of that operation's subtrees (Plotkin and Power; Bauer, "What is
   algebraic about algebraic effects and handlers?": "the set of well-founded
   trees built inductively"). `forever_is_not_algebraic` proves the owner's
   sentence, "effects that can continue forever are NOT algebraic by
   definition": no tree has an infinite run. So divergence is not something a
   handler arm may do and still be a handler. It is a separate effect, `div`
   (Plotkin and Pretnar add it as an extra operation, "div : 1 -> 0
   representing nontermination", and leave the category of sets to do it),
   and the checker tracks it in the row.

   Part two is the scheduler model, and it keeps the two kinds of code apart.
   `running false left` is algebraic code: `left` bounds the steps to its
   return, it has no poll and needs none. `running true left` is code with
   `div` in its row: the compiler puts a poll at every loop back-edge and call,
   and `left` counts the steps before the next poll is forced. Only a poll
   that passes can give a fiber more steps, and only `div` code has one.
   Handler arms and `finally` clauses are algebraic by rule (no `div` in their
   rows), which is why `cleaning` is a plain count and not an assumption.

   A scheduler step is a step of this fiber (`FiberStep`) or of anything else
   (`Tick`: other fibers run, the clock moves). There is no yield step: every
   theorem holds for code that never yields. `copies` is the number of
   multishot continuation copies the fiber holds. The deadline and the poll
   budget belong to the fiber, not to a continuation, so capturing, cloning
   and resuming a copy are ordinary steps that spend budget and can never buy
   time; each copy is released once, in cleanup. Cloning and resuming also
   check the deadline themselves: at or after it they are refused and the
   fiber is cancelled (`cancel`), so the tie at `clock = deadline` goes to
   the deadline (`expired_copies_frozen`).

   Assumptions, all of them: the clock never goes backwards and no other
   fiber changes this fiber's state (`Tick`); polls in `div` code are at most
   `K` steps apart; cleanup takes at most `C` steps plus one per copy.
   Fairness is not assumed: the bounds count this fiber's own steps, and a
   scheduler that runs the fiber once in every `F` steps multiplies them by
   `F`, which is arithmetic not proved here.

   The theorems: a fiber that is algebraic or past its deadline burns fuel on
   every step (`fiber_step_burns_fuel`), so it takes at most `fuel` more
   steps (`steps_bounded`, `fuel_at_most`) and is then `done`
   (`terminal_within_bound`), with every copy released
   (`done_holds_no_copies`); algebraic code needs no deadline for this
   (`algebraic_needs_no_deadline`); `div` code before its deadline has no
   bound at all (`diverging_unbounded_before_deadline`), so the deadline is
   what stops it; the abort is delivered within `left + 1` steps
   (`cancellation_delivered`); an unfinished fiber can always step
   (`not_done_can_step`); `done` takes no step (`done_is_final`).

   The active runtime implements single-resume continuations only
   (`[MULTI-DEFERRED]`: `ActiveTransition` excludes `.clone` and preserves
   `copies ≤ 1`). The general `copies : Nat` and `.clone` proofs are kept
   alongside it as future design for multishot continuations. -/
namespace FiberDeadline

/-! Part one: algebraic means well-founded. -/

/-- A computation over operations `Op`, each answered with a `B`, returning an `A`. -/
inductive Tree (Op B A : Type) where
  | ret : A → Tree Op B A
  | op : Op → (B → Tree Op B A) → Tree Op B A

variable {Op B A : Type}

/-- `Child s t`: after one operation answered, `t` continues as `s`. -/
inductive Child : Tree Op B A → Tree Op B A → Prop
  | answer (o : Op) (k : B → Tree Op B A) (b : B) : Child (k b) (.op o k)

theorem tree_accessible (t : Tree Op B A) : Acc Child t := by
  induction t with
  | ret a => exact ⟨_, fun s child => nomatch child⟩
  | op o k ih =>
    refine ⟨_, fun s child => ?_⟩
    cases child with
    | answer _ _ b => exact ih b

theorem no_chain_from {t : Tree Op B A} (acc : Acc Child t) :
    ∀ (run : Nat → Tree Op B A) (n : Nat), run n = t →
      (∀ i, Child (run (i + 1)) (run i)) → False := by
  induction acc with
  | intro t _ ih =>
    intro run n here chain
    exact ih (run (n + 1)) (here ▸ chain n) run (n + 1) rfl chain

/-- A computation that can continue for ever is not algebraic: no tree has an infinite run. -/
theorem forever_is_not_algebraic (run : Nat → Tree Op B A)
    (chain : ∀ i, Child (run (i + 1)) (run i)) : False :=
  no_chain_from (tree_accessible (run 0)) run 0 rfl chain

/-! Part two: the scheduler. -/

inductive Exit where
  | returned
  | deadlineExceeded

inductive Phase where
  | running (div : Bool) (left : Nat)
  | cleaning (exit : Exit) (left : Nat)
  | done (exit : Exit)

structure World where
  clock : Nat
  phase : Phase
  copies : Nat

/-- One step of the fiber. `K` is the poll bound, `C` the cleanup bound, `d` the deadline. -/
inductive FiberStep (K C d : Nat) : World → World → Prop
  | work {t left m : Nat} {div : Bool} :
      FiberStep K C d ⟨t, .running div (left + 1), m⟩ ⟨t, .running div left, m⟩
  | clone {t left m : Nat} {div : Bool} : (div = false ∨ t < d) →
      FiberStep K C d ⟨t, .running div (left + 1), m⟩ ⟨t, .running div left, m + 1⟩
  | resume {t left m : Nat} {div : Bool} : (div = false ∨ t < d) →
      FiberStep K C d ⟨t, .running div (left + 1), m + 1⟩ ⟨t, .running div left, m⟩
  | pollPass {t left m : Nat} : t < d →
      FiberStep K C d ⟨t, .running true left, m⟩ ⟨t, .running true K, m⟩
  | cancel {t left m c : Nat} : d ≤ t → c ≤ C →
      FiberStep K C d ⟨t, .running true left, m⟩ ⟨t, .cleaning .deadlineExceeded c, m⟩
  | ret {t left m c : Nat} {div : Bool} : (div = false ∨ t < d) → c ≤ C →
      FiberStep K C d ⟨t, .running div left, m⟩ ⟨t, .cleaning .returned c, m⟩
  | clean {exit : Exit} {t c m : Nat} : FiberStep K C d ⟨t, .cleaning exit (c + 1), m⟩ ⟨t, .cleaning exit c, m⟩
  | drop {exit : Exit} {t c m : Nat} : FiberStep K C d ⟨t, .cleaning exit c, m + 1⟩ ⟨t, .cleaning exit c, m⟩
  | finish {exit : Exit} {t : Nat} : FiberStep K C d ⟨t, .cleaning exit 0, 0⟩ ⟨t, .done exit, 0⟩

/-- A step of anything else: the clock may move forward, this fiber does not change. -/
inductive Tick : World → World → Prop
  | tick {t t' m : Nat} {p : Phase} : t ≤ t' → Tick ⟨t, p, m⟩ ⟨t', p, m⟩

/-- A scheduler run, counting this fiber's own steps. -/
inductive Run (K C d : Nat) : World → Nat → World → Prop
  | stop {w : World} : Run K C d w 0 w
  | tick {w mid w' : World} {n : Nat} : Tick w mid → Run K C d mid n w' → Run K C d w n w'
  | fiber {w mid w' : World} {n : Nat} :
      FiberStep K C d w mid → Run K C d mid n w' → Run K C d w (n + 1) w'

/-- Code with no `div` in its row, cleanup, or nothing. -/
def Algebraic : Phase → Prop
  | .running true _ => False
  | _ => True

/-- Nothing can give this fiber more steps: it is algebraic, or its deadline has passed. -/
def Settled (d : Nat) (w : World) : Prop := d ≤ w.clock ∨ Algebraic w.phase

/-- The most steps the fiber can still take once settled. -/
def fuel (C : Nat) (w : World) : Nat :=
  match w.phase with
  | .running _ left => (C + 2) + w.copies + left + left
  | .cleaning _ c => (c + 1) + w.copies
  | .done _ => 0

variable {K C d : Nat}

theorem tick_keeps_settled {w w' : World} (step : Tick w w') (settled : Settled d w) :
    Settled d w' := by
  cases step with
  | tick later => exact settled.elim (fun expired => .inl (Nat.le_trans expired later)) .inr

theorem algebraic_running {div : Bool} {left left' : Nat}
    (alg : Algebraic (.running div left)) : Algebraic (.running div left') := by
  cases div with
  | false => exact trivial
  | true => exact alg.elim

theorem fiber_step_keeps_settled {w w' : World} (step : FiberStep K C d w w')
    (settled : Settled d w) : Settled d w' := by
  cases step with
  | work => exact settled.elim .inl fun alg => .inr (algebraic_running alg)
  | clone _ => exact settled.elim .inl fun alg => .inr (algebraic_running alg)
  | resume _ => exact settled.elim .inl fun alg => .inr (algebraic_running alg)
  | pollPass _ => exact settled.elim .inl fun alg => alg.elim
  | cancel _ _ => exact .inr trivial
  | ret _ _ => exact .inr trivial
  | clean => exact .inr trivial
  | drop => exact .inr trivial
  | finish => exact .inr trivial

theorem two_more (a left : Nat) : a + (left + 1) + (left + 1) = (a + left + left) + 2 :=
  congrArg Nat.succ (Nat.succ_add (a + left) left)

theorem one_more (a left : Nat) : a + 1 + left + left = (a + left + left) + 1 := by
  rw [Nat.succ_add a left, Nat.succ_add (a + left) left]

theorem work_burns (a left : Nat) : a + left + left < a + (left + 1) + (left + 1) := by
  rw [two_more]; exact Nat.lt_succ_of_lt (Nat.lt_succ_self _)

theorem clone_burns (a left : Nat) : a + 1 + left + left < a + (left + 1) + (left + 1) := by
  rw [two_more, one_more]; exact Nat.lt_succ_self _

theorem resume_burns (a left : Nat) : a + left + left < a + 1 + (left + 1) + (left + 1) := by
  rw [two_more (a + 1), one_more]
  exact Nat.lt_succ_of_lt (Nat.lt_succ_of_lt (Nat.lt_succ_self _))

theorem cleanup_fits {c m left : Nat} (bound : c ≤ C) :
    (c + 1) + m < (C + 2) + m + left + left :=
  Nat.lt_of_lt_of_le
    (Nat.add_lt_add_right (Nat.succ_le_succ (Nat.succ_le_succ bound)) m)
    (Nat.le_trans (Nat.le_add_right _ left) (Nat.le_add_right _ left))

/-- A settled fiber burns fuel on every step: no poll can pass, and a copy buys nothing. -/
theorem fiber_step_burns_fuel {w w' : World} (step : FiberStep K C d w w')
    (settled : Settled d w) : fuel C w' < fuel C w := by
  cases step with
  | @work t left m div =>
    exact work_burns ((C + 2) + m) left
  | @clone t left m div _ =>
    exact clone_burns ((C + 2) + m) left
  | @resume t left m div _ =>
    exact resume_burns ((C + 2) + m) left
  | pollPass early =>
    exact settled.elim
      (fun expired => absurd (Nat.lt_of_lt_of_le early expired) (Nat.lt_irrefl _))
      (fun alg => alg.elim)
  | cancel _ bound => exact cleanup_fits bound
  | ret _ bound => exact cleanup_fits bound
  | @clean _ t c m => exact Nat.add_lt_add_right (Nat.lt_succ_self (c + 1)) m
  | @drop _ t c m => exact Nat.lt_succ_self _
  | finish => exact Nat.succ_pos 0

theorem tick_keeps_fuel {w w' : World} (step : Tick w w') : fuel C w' = fuel C w := by
  cases step with
  | tick _ => rfl

/-- A settled fiber takes at most `fuel` more steps, whatever else runs. -/
theorem steps_bounded {w w' : World} {n : Nat} (run : Run K C d w n w')
    (settled : Settled d w) : n + fuel C w' ≤ fuel C w := by
  induction run with
  | stop => exact Nat.le_of_eq (Nat.zero_add _)
  | tick step _ ih =>
    exact tick_keeps_fuel (C := C) step ▸ ih (tick_keeps_settled step settled)
  | @fiber w mid w' n step _ ih =>
    have rest : n + fuel C w' ≤ fuel C mid := ih (fiber_step_keeps_settled step settled)
    have burn : fuel C mid < fuel C w := fiber_step_burns_fuel step settled
    have moved : n + 1 + fuel C w' = (n + fuel C w') + 1 := Nat.succ_add n _
    exact moved ▸ Nat.le_trans (Nat.succ_le_succ rest) burn

/-- From any state the compiler can produce, the fuel is at most `C + 2 + copies + 2K`. -/
theorem fuel_at_most {t left m : Nat} {div : Bool} (inBudget : left ≤ K) :
    fuel C ⟨t, .running div left, m⟩ ≤ (C + 2) + m + K + K :=
  Nat.add_le_add (Nat.add_le_add_left inBudget _) inBudget

theorem no_fuel_is_done {w : World} (empty : fuel C w = 0) : ∃ exit, w.phase = .done exit := by
  cases w with
  | mk t p m =>
    cases p with
    | running div left =>
      have base : C + 2 = 0 :=
        (Nat.add_eq_zero_iff.mp (Nat.add_eq_zero_iff.mp (Nat.add_eq_zero_iff.mp empty).1).1).1
      exact nomatch base
    | cleaning _ c => exact nomatch (Nat.add_eq_zero_iff.mp empty).1
    | done exit => exact ⟨exit, rfl⟩

theorem nothing_left {n k : Nat} (fits : n + k ≤ n) : k = 0 := by
  cases k with
  | zero => rfl
  | succ k =>
    exact absurd (Nat.lt_of_lt_of_le (Nat.lt_add_of_pos_right (Nat.succ_pos k)) fits)
      (Nat.lt_irrefl n)

/-- Liveness with a bound: after `fuel` of its own steps a settled fiber is done. -/
theorem terminal_within_bound {w w' : World} {n : Nat} (run : Run K C d w n w')
    (settled : Settled d w) (enough : fuel C w ≤ n) : ∃ exit, w'.phase = .done exit :=
  no_fuel_is_done (nothing_left (Nat.le_trans (steps_bounded run settled) enough))

/-- Algebraic code stops on its own: no deadline, no poll, no clock in the statement. -/
theorem algebraic_needs_no_deadline {w w' : World} {n : Nat} (run : Run K C d w n w')
    (alg : Algebraic w.phase) (enough : fuel C w ≤ n) : ∃ exit, w'.phase = .done exit :=
  terminal_within_bound run (.inr alg) enough

/-- `div` code before its deadline has no bound: it can take any number of steps. -/
theorem diverging_unbounded_before_deadline {t m : Nat} (early : t < d) :
    ∀ (n left : Nat), Run K C d ⟨t, .running true left, m⟩ n ⟨t, .running true (if n = 0 then left else K), m⟩
  | 0, _ => .stop
  | 1, _ => .fiber (.pollPass early) .stop
  | n + 2, _ => .fiber (.pollPass early) (diverging_unbounded_before_deadline early (n + 1) K)

/-- A finished fiber takes no further step. -/
theorem done_is_final {exit : Exit} {t m : Nat} {w' : World} : ¬ FiberStep K C d ⟨t, .done exit, m⟩ w' :=
  fun step => nomatch step

/-- Every copy was released by the time the fiber is done: nothing is left to resume. -/
theorem done_holds_no_copies {exit : Exit} {w w' : World} (step : FiberStep K C d w w')
    (finished : w'.phase = .done exit) : w'.copies = 0 := by
  cases step with
  | finish => rfl
  | work => exact nomatch finished
  | clone _ => exact nomatch finished
  | resume _ => exact nomatch finished
  | pollPass _ => exact nomatch finished
  | cancel _ _ => exact nomatch finished
  | ret _ _ => exact nomatch finished
  | clean => exact nomatch finished
  | drop => exact nomatch finished

/-- The fiber has left its own code: the abort was raised or it returned. -/
def Stopped : Phase → Prop
  | .running _ _ => False
  | _ => True

/-- After the deadline no continuation is cloned or resumed: the copy count of a fiber
    still in its own code cannot change, so a late resume buys nothing at all. -/
theorem expired_copies_frozen {w w' : World} (step : FiberStep K C d w w')
    (expired : d ≤ w.clock) {left : Nat} (timed : w.phase = .running true left)
    (still : ¬ Stopped w'.phase) : w'.copies = w.copies := by
  cases step with
  | work => rfl
  | clone allowed | resume allowed =>
    have timedMode := (Phase.running.inj timed).1
    rw [timedMode] at allowed
    exact allowed.elim (fun impossible => nomatch impossible) (fun early => (Nat.not_lt_of_ge expired early).elim)
  | pollPass _ => rfl
  | cancel _ _ => rfl
  | ret _ _ => rfl
  | clean => exact absurd trivial still
  | drop => exact absurd trivial still
  | finish => exact absurd trivial still

/-- At or after the deadline a fiber still in its own code can always be cancelled, at a
    poll, a clone or a resume alike. -/
theorem expired_can_cancel {t left m : Nat} (expired : d ≤ t) :
    FiberStep K C d ⟨t, .running true left, m⟩ ⟨t, .cleaning .deadlineExceeded 0, m⟩ :=
  .cancel expired (Nat.zero_le C)

/-- Equality belongs to expiry, even if the worker's next instruction would return. -/
theorem expired_return_rejected {t left m c : Nat} (expired : d ≤ t) :
    ¬ FiberStep K C d ⟨t, .running true left, m⟩ ⟨t, .cleaning .returned c, m⟩ := by
  intro step
  cases step with
  | ret eligible _ =>
    exact eligible.elim (fun impossible => nomatch impossible) (Nat.not_lt_of_ge expired)

/-- An unfinished fiber can always take a step: it cannot hang short of `done`. -/
theorem not_done_can_step {t m : Nat} {p : Phase} (unfinished : ∀ exit, p ≠ .done exit) :
    ∃ w', FiberStep K C d ⟨t, p, m⟩ w' :=
  match p, m, unfinished with
  | .running false _, _, _ => ⟨_, .ret (.inl rfl) (Nat.zero_le C)⟩
  | .running true _, _, _ =>
    if early : t < d then ⟨_, .ret (.inr early) (Nat.zero_le C)⟩
    else ⟨_, expired_can_cancel (Nat.le_of_not_gt early)⟩
  | .cleaning _ (_ + 1), _, _ => ⟨_, .clean⟩
  | .cleaning _ 0, _ + 1, _ => ⟨_, .drop⟩
  | .cleaning _ 0, 0, _ => ⟨_, .finish⟩
  | .done exit, _, isDone => absurd rfl (isDone exit)

theorem fiber_step_keeps_stopped {w w' : World} (step : FiberStep K C d w w')
    (stopped : Stopped w.phase) : Stopped w'.phase := by
  cases step with
  | work => exact stopped.elim
  | clone _ => exact stopped.elim
  | resume _ => exact stopped.elim
  | pollPass _ => exact stopped.elim
  | cancel _ _ => exact stopped.elim
  | ret _ _ => exact stopped.elim
  | clean => exact trivial
  | drop => exact trivial
  | finish => exact trivial

theorem run_keeps_stopped {w w' : World} {n : Nat} (run : Run K C d w n w')
    (stopped : Stopped w.phase) : Stopped w'.phase := by
  induction run with
  | stop => exact stopped
  | tick step _ ih =>
    cases step with
    | tick _ => exact ih stopped
  | fiber step _ ih => exact ih (fiber_step_keeps_stopped step stopped)

theorem spent_one {n left' l : Nat} (spent : n + left' ≤ l) : n + 1 + left' ≤ l + 1 :=
  (Nat.succ_add n left') ▸ Nat.succ_le_succ spent

/-- While the fiber is still in its own code after the deadline, its poll budget pays
    for every step, whether it works, clones a continuation or resumes one. -/
theorem still_running_spent {w w' : World} {n left left' : Nat} {div div' : Bool}
    (run : Run K C d w n w') (expired : d ≤ w.clock) (start : w.phase = .running div left)
    (still : w'.phase = .running div' left') : n + left' ≤ left := by
  induction run generalizing left div with
  | stop =>
    have same : Phase.running div left = Phase.running div' left' := start.symm.trans still
    exact (Phase.running.inj same).2 ▸ Nat.le_of_eq (Nat.zero_add _)
  | tick step _ ih =>
    cases step with
    | tick later => exact ih (Nat.le_trans expired later) start still
  | @fiber w mid w' n step rest ih =>
    cases step with
    | work | clone _ | resume _ =>
      exact (Phase.running.inj start).2 ▸ spent_one (ih expired rfl still)
    | pollPass early => exact absurd (Nat.lt_of_lt_of_le early expired) (Nat.lt_irrefl _)
    | cancel _ _ =>
      exact absurd (show Stopped (Phase.running div' left') from still ▸ run_keeps_stopped rest trivial) id
    | ret _ _ =>
      exact absurd (show Stopped (Phase.running div' left') from still ▸ run_keeps_stopped rest trivial) id
    | clean => exact nomatch start
    | drop => exact nomatch start
    | finish => exact nomatch start

/-- An untimed fiber cannot take the transition that raises a deadline abort. -/
theorem untimed_cannot_expire {t left m c : Nat} :
    ¬ FiberStep K C d ⟨t, .running false left, m⟩ ⟨t, .cleaning .deadlineExceeded c, m⟩ :=
  fun step => nomatch step

/-- Once an executing timed fiber expires, its only exit is deadline cancellation. -/
def DeadlinePath : Phase → Prop
  | .running timed _ => timed = true
  | .cleaning exit _ | .done exit => exit = .deadlineExceeded

theorem expired_step_preserves_deadline_path {w w' : World} (step : FiberStep K C d w w')
    (expired : d ≤ w.clock) (path : DeadlinePath w.phase) : DeadlinePath w'.phase := by
  cases step with
  | work | clone _ | resume _ | pollPass _ | clean | drop | finish => exact path
  | cancel _ _ => rfl
  | ret allowed _ =>
    rw [show _ = true from path] at allowed
    exact allowed.elim (fun impossible => nomatch impossible) (fun early => (Nat.not_lt_of_ge expired early).elim)

theorem expired_run_preserves_deadline_path {w w' : World} {n : Nat} (run : Run K C d w n w')
    (expired : d ≤ w.clock) (path : DeadlinePath w.phase) : DeadlinePath w'.phase := by
  induction run with
  | stop => exact path
  | tick step _ ih =>
    cases step with
    | tick later => exact ih (Nat.le_trans expired later) path
  | @fiber w mid w' n step _ ih =>
    have sameClock : w.clock = mid.clock := by cases step <;> rfl
    exact ih (sameClock ▸ expired) (expired_step_preserves_deadline_path step expired path)

/-- After one poll budget of its own steps, an expired timed worker enters
    cleanup or finishes, with the timeout outcome in either state. -/
theorem cancellation_delivered {w w' : World} {n left : Nat}
    (run : Run K C d w n w') (expired : d ≤ w.clock) (start : w.phase = .running true left)
    (more : left < n) : Stopped w'.phase ∧ DeadlinePath w'.phase := by
  refine ⟨?_, expired_run_preserves_deadline_path run expired (start.symm ▸ rfl)⟩
  match stillPhase : w'.phase with
  | .running _ left' =>
    exact absurd (Nat.lt_of_lt_of_le more (Nat.le_trans (Nat.le_add_right n left')
      (still_running_spent run expired start stillPhase))) (Nat.lt_irrefl _)
  | .cleaning _ _ => trivial
  | .done _ => trivial

/-! Part three: active single-resume path ([MULTI-DEFERRED], [ERR-DEADLINE]).
    Multishot `.clone` and unbounded `copies` above remain as future design. -/

/-- Active single-resume transitions: `FiberStep` without multishot `.clone`. -/
inductive ActiveStep (K C d : Nat) : World → World → Prop
  | work {t left m : Nat} {div : Bool} :
      ActiveStep K C d ⟨t, .running div (left + 1), m⟩ ⟨t, .running div left, m⟩
  | resume {t left m : Nat} {div : Bool} : (div = false ∨ t < d) →
      ActiveStep K C d ⟨t, .running div (left + 1), m + 1⟩ ⟨t, .running div left, m⟩
  | pollPass {t left m : Nat} : t < d →
      ActiveStep K C d ⟨t, .running true left, m⟩ ⟨t, .running true K, m⟩
  | cancel {t left m c : Nat} : d ≤ t → c ≤ C →
      ActiveStep K C d ⟨t, .running true left, m⟩ ⟨t, .cleaning .deadlineExceeded c, m⟩
  | ret {t left m c : Nat} {div : Bool} : (div = false ∨ t < d) → c ≤ C →
      ActiveStep K C d ⟨t, .running div left, m⟩ ⟨t, .cleaning .returned c, m⟩
  | clean {exit : Exit} {t c m : Nat} : ActiveStep K C d ⟨t, .cleaning exit (c + 1), m⟩ ⟨t, .cleaning exit c, m⟩
  | drop {exit : Exit} {t c m : Nat} : ActiveStep K C d ⟨t, .cleaning exit c, m + 1⟩ ⟨t, .cleaning exit c, m⟩
  | finish {exit : Exit} {t : Nat} : ActiveStep K C d ⟨t, .cleaning exit 0, 0⟩ ⟨t, .done exit, 0⟩

def ActiveStep.toFiberStep {w w' : World} : ActiveStep K C d w w' → FiberStep K C d w w'
  | .work => .work
  | .resume h => .resume h
  | .pollPass h => .pollPass h
  | .cancel h c => .cancel h c
  | .ret h c => .ret h c
  | .clean => .clean
  | .drop => .drop
  | .finish => .finish

/-- Every active single-resume step preserves `copies ≤ 1` (no cloning). -/
theorem active_step_preserves_single_copy {w w' : World}
    (step : ActiveStep K C d w w') (single : w.copies ≤ 1) : w'.copies ≤ 1 := by
  cases step with
  | resume _ | drop => exact Nat.le_trans (Nat.le_succ _) single
  | work | pollPass _ | cancel _ _ | ret _ _ | clean | finish => exact single

/-- A run whose fiber steps stay on the active single-resume surface. -/
inductive ActiveRun (K C d : Nat) : World → Nat → World → Prop
  | stop {w : World} : ActiveRun K C d w 0 w
  | tick {w mid w' : World} {n : Nat} : Tick w mid → ActiveRun K C d mid n w' → ActiveRun K C d w n w'
  | fiber {w mid w' : World} {n : Nat} : ActiveStep K C d w mid → ActiveRun K C d mid n w' → ActiveRun K C d w (n + 1) w'

theorem active_run_to_run {w w' : World} {n : Nat} (run : ActiveRun K C d w n w') : Run K C d w n w' := by
  induction run with
  | stop => exact .stop
  | tick t _ ih => exact .tick t ih
  | fiber s _ ih => exact .fiber s.toFiberStep ih

theorem active_run_preserves_single_copy {w w' : World} {n : Nat}
    (run : ActiveRun K C d w n w') (single : w.copies ≤ 1) : w'.copies ≤ 1 := by
  induction run with
  | stop => exact single
  | tick t _ ih => cases t; exact ih single
  | fiber s _ ih => exact ih (active_step_preserves_single_copy s single)

end FiberDeadline
