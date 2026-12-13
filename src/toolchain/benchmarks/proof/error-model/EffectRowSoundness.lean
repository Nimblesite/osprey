/-
[ERR-MODEL-SEVEN] Effect rows are sound across handlers, fibers and multishot.

`TrySurfaceProofs.lean` proves `try` and `?:` sound for arithmetic alone. This file
adds what that model lacks: a user abort effect with its handler (rules 4 and 5), a
fiber boundary and a C call (rule 8) and a multishot choice with its handler (rule 11), under one
type-and-row checker. The theorems say that a program the checker accepts with an
empty row returns a value: no fault, no unhandled abort and no unhandled choice is
left at run time; that nothing but a value comes out of a fiber; and that under a
multishot handler each branch of a `try` gets its own `Result`.

It is a model of the rules, not of the compiler.
-/
namespace EffectRows

def maxI : Int := 9223372036854775807
def minI : Int := -9223372036854775808

inductive Kind | overflow | divideByZero
  deriving DecidableEq, Repr

inductive Ty
  | int
  | res (t : Ty)      -- Result<t, ArithFault>
  | pair (t : Ty)     -- the two answers of a multishot handler
  deriving DecidableEq, Repr

/-- An effect row: which of the three effects may still escape. -/
structure Row where
  arith : Bool
  abort : Bool
  choose : Bool
  deriving DecidableEq, Repr

def Row.none : Row := ⟨false, false, false⟩
def Row.union (a b : Row) : Row := ⟨a.arith || b.arith, a.abort || b.abort, a.choose || b.choose⟩

inductive Op | add | mul | div
  deriving DecidableEq, Repr

inductive Expr
  | lit (n : Int)
  | pick (a b : Expr)          -- `if perform Choose.pick() { a } else { b }`
  | bin (op : Op) (a b : Expr) -- checked arithmetic
  | try_ (e : Expr)            -- `try e`
  | elvis (e d : Expr)         -- `e ?: d`
  | fail (e : Expr)            -- `perform Fail.die(e)`, a user abort
  | handleFail (e h : Expr)    -- `handle Fail { die _ => h } in e`
  | handleChoose (e : Expr)    -- `handle Choose { pick => (resume(true), resume(false)) } in e`
  | spawnAwait (e : Expr)      -- `await(spawn e)`
  | foreign (e : Expr)         -- a callback run under a C frame
  deriving Repr

inductive Val
  | int (n : Int)
  | ok (v : Val)
  | err (k : Kind)
  | pair (a b : Val)
  deriving DecidableEq, Repr

/-- What running an expression can produce. `wrong` is a type confusion. -/
inductive Out
  | val (v : Val)
  | fault (k : Kind)
  | aborted (n : Int)
  | noChoice          -- a `pick` with no handler in this fiber
  | wrong
  deriving DecidableEq, Repr

/-- Compare the magnitude directly, including the offset in Int.negSucc. -/
def inRange : Int → Bool
  | .ofNat n | .negSucc n => Nat.ble n 9223372036854775807

theorem in_range_iff (z : Int) : inRange z = true ↔ minI ≤ z ∧ z ≤ maxI := by
  cases z with
  | ofNat n =>
    change Nat.ble n 9223372036854775807 = true ↔ minI ≤ (n : Int) ∧
      (n : Int) ≤ ((9223372036854775807 : Nat) : Int)
    rw [Nat.ble_eq, Int.ofNat_le]
    exact ⟨fun h => ⟨Int.neg_ofNat_le_ofNat 9223372036854775808 n, h⟩, And.right⟩
  | negSucc n =>
    have lower : minI ≤ Int.negSucc n ↔ n ≤ 9223372036854775807 := by
      change -((9223372036854775808 : Nat) : Int) ≤ Int.negSucc n ↔ _
      rw [Int.negSucc_eq, Int.neg_le_neg_iff]
      change ((n + 1 : Nat) : Int) ≤ ((Nat.succ 9223372036854775807 : Nat) : Int) ↔ _
      rw [Int.ofNat_le, Nat.succ_le_succ_iff]
    have upper : Int.negSucc n ≤ maxI :=
      Int.le_trans (Int.negSucc_le_zero n) (Int.ofNat_zero_le 9223372036854775807)
    rw [inRange, Nat.ble_eq, lower]
    exact ⟨fun h => ⟨h, upper⟩, And.left⟩

def checked (z : Int) : Out :=
  if inRange z then .val (.int z) else .fault .overflow

def binVal : Op → Int → Int → Out
  | .add, x, y => checked (x + y)
  | .mul, x, y => checked (x * y)
  | .div, x, y => if y = 0 then .fault .divideByZero else checked (Int.tdiv x y)

/-- `c` is the answer of the enclosing multishot handler, if this fiber has one. -/
def eval (c : Option Bool) : Expr → Out
  | .lit n => .val (.int n)
  | .pick a b =>
    match c with
    | none => .noChoice
    | some true => eval c a
    | some false => eval c b
  | .bin op a b =>
    match eval c a with
    | .val (.int x) =>
      (match eval c b with
       | .val (.int y) => binVal op x y
       | .val _ => .wrong
       | o => o)
    | .val _ => .wrong
    | o => o
  | .try_ e =>
    match eval c e with
    | .val v => .val (.ok v)
    | .fault k => .val (.err k)
    | o => o
  | .elvis e d =>
    match eval c e with
    | .val (.ok v) => .val v
    | .val (.err _) => eval c d
    | .val _ => .wrong
    | o => o
  | .fail e =>
    match eval c e with
    | .val (.int n) => .aborted n
    | .val _ => .wrong
    | o => o
  | .handleFail e h =>
    match eval c e with
    | .aborted _ => eval c h
    | o => o
  | .handleChoose e =>
    match eval (some true) e with
    | .val v1 =>
      (match eval (some false) e with
       | .val v2 => .val (.pair v1 v2)
       | o => o)
    | o => o
  | .spawnAwait e => eval none e   -- a fiber starts with no handlers of its spawner
  | .foreign e => eval none e      -- no handler is reachable through a C frame

def typeOf : Expr → Option (Ty × Row)
  | .lit _ => some (.int, Row.none)
  | .pick a b =>
    match typeOf a, typeOf b with
    | some (ta, ra), some (tb, rb) =>
      if ta = tb then some (ta, { Row.union ra rb with choose := true }) else none
    | _, _ => none
  | .bin _ a b =>
    match typeOf a, typeOf b with
    | some (.int, ra), some (.int, rb) => some (.int, { Row.union ra rb with arith := true })
    | _, _ => none
  | .try_ e =>
    match typeOf e with
    | some (t, r) => some (.res t, { r with arith := false })
    | none => none
  | .elvis e d =>
    match typeOf e, typeOf d with
    | some (.res t, re), some (td, rd) => if t = td then some (t, Row.union re rd) else none
    | _, _ => none
  | .fail e =>
    match typeOf e with
    | some (.int, r) => some (.int, { r with abort := true })
    | _ => none
  | .handleFail e h =>
    match typeOf e, typeOf h with
    | some (t, re), some (th, rh) =>
      if t = th then some (t, Row.union { re with abort := false } rh) else none
    | _, _ => none
  | .handleChoose e =>
    match typeOf e with
    | some (t, r) => some (.pair t, { r with choose := false })
    | none => none
  | .spawnAwait e =>
    match typeOf e with
    | some (t, r) => if r = Row.none then some (t, Row.none) else none   -- rule 8
    | none => none
  | .foreign e =>
    match typeOf e with
    | some (t, r) => if r = Row.none then some (t, Row.none) else none   -- rule 8
    | none => none

inductive HasTy : Val → Ty → Prop
  | int (n : Int) : HasTy (.int n) .int
  | ok {v : Val} {t : Ty} : HasTy v t → HasTy (.ok v) (.res t)
  | err (k : Kind) (t : Ty) : HasTy (.err k) (.res t)
  | pair {a b : Val} {t : Ty} : HasTy a t → HasTy b t → HasTy (.pair a b) (.pair t)

/-- The row accounts for the outcome: a value has the type, and anything else is in the row. -/
def Sound (c : Option Bool) (o : Out) (t : Ty) (r : Row) : Prop :=
  match o with
  | .val v => HasTy v t
  | .fault _ => r.arith = true
  | .aborted _ => r.abort = true
  | .noChoice => r.choose = true ∧ c = none
  | .wrong => False

def Row.le (a b : Row) : Prop :=
  (a.arith = true → b.arith = true) ∧ (a.abort = true → b.abort = true) ∧
  (a.choose = true → b.choose = true)

theorem Sound.mono {c : Option Bool} {o : Out} {t : Ty} {r r' : Row}
    (h : Sound c o t r) (le : Row.le r r') : Sound c o t r' := by
  cases o with
  | val v => exact h
  | fault k => exact le.1 h
  | aborted n => exact le.2.1 h
  | noChoice => exact ⟨le.2.2 h.1, h.2⟩
  | wrong => exact h

theorem checked_sound (c : Option Bool) (z : Int) (r : Row) (h : r.arith = true) :
    Sound c (checked z) .int r := by
  unfold checked
  split
  · exact HasTy.int z
  · exact h

theorem binVal_sound (c : Option Bool) (op : Op) (x y : Int) (r : Row) (h : r.arith = true) :
    Sound c (binVal op x y) .int r := by
  cases op
  · exact checked_sound c _ r h
  · exact checked_sound c _ r h
  · show Sound c (if y = 0 then Out.fault Kind.divideByZero else checked (Int.tdiv x y)) .int r
    split
    · exact h
    · exact checked_sound c _ r h

/-- **Soundness.** Whatever an accepted expression does is in its type or its row. -/
theorem sound : ∀ (e : Expr) (c : Option Bool) (t : Ty) (r : Row),
    typeOf e = some (t, r) → Sound c (eval c e) t r := by
  intro e
  induction e with
  | lit n =>
    intro c t r h
    simp [typeOf] at h
    obtain ⟨rfl, rfl⟩ := h
    exact HasTy.int n
  | pick a b iha ihb =>
    intro c t r h
    simp only [typeOf] at h
    split at h
    · rename_i ta ra tb rb ha hb
      split at h
      · rename_i heq
        simp at h
        obtain ⟨rfl, rfl⟩ := h
        subst heq
        cases c with
        | none => exact ⟨rfl, rfl⟩
        | some b' =>
          cases b' with
          | true =>
            exact (iha (some true) _ _ ha).mono
              ⟨by intro x; simp [Row.union, x], by intro x; simp [Row.union, x], by intro _; rfl⟩
          | false =>
            exact (ihb (some false) _ _ hb).mono
              ⟨by intro x; simp [Row.union, x], by intro x; simp [Row.union, x], by intro _; rfl⟩
      · simp at h
    · simp at h
  | bin op a b iha ihb =>
    intro c t r h
    simp only [typeOf] at h
    split at h
    · rename_i ra rb ha hb
      simp at h
      obtain ⟨rfl, rfl⟩ := h
      have sa := iha c _ _ ha
      have sb := ihb c _ _ hb
      simp only [eval]
      cases ea : eval c a with
      | val va =>
        rw [ea] at sa
        cases sa with
        | int x =>
          cases eb : eval c b with
          | val vb =>
            rw [eb] at sb
            cases sb with
            | int y => exact binVal_sound c op x y _ rfl
          | fault k => exact rfl
          | aborted n => rw [eb] at sb; simp [Sound] at sb ⊢; simp [Row.union, sb]
          | noChoice => rw [eb] at sb; simp [Sound] at sb ⊢; simp [Row.union, sb]
          | wrong => rw [eb] at sb; exact sb
      | fault k => exact rfl
      | aborted n => rw [ea] at sa; simp [Sound] at sa ⊢; simp [Row.union, sa]
      | noChoice => rw [ea] at sa; simp [Sound] at sa ⊢; simp [Row.union, sa]
      | wrong => rw [ea] at sa; exact sa
    · simp at h
  | try_ e ih =>
    intro c t r h
    simp only [typeOf] at h
    split at h
    · rename_i t' r' he
      simp at h
      obtain ⟨rfl, rfl⟩ := h
      have s := ih c _ _ he
      simp only [eval]
      cases ee : eval c e with
      | val v => rw [ee] at s; exact HasTy.ok s
      | fault k => exact HasTy.err k _
      | aborted n => rw [ee] at s; exact s
      | noChoice => rw [ee] at s; exact s
      | wrong => rw [ee] at s; exact s
    · simp at h
  | elvis e d ihe ihd =>
    intro c t r h
    simp only [typeOf] at h
    split at h
    · rename_i t' re td rd he hd
      split at h
      · rename_i heq
        simp at h
        obtain ⟨rfl, rfl⟩ := h
        subst heq
        have se := ihe c _ _ he
        have sd := ihd c _ _ hd
        simp only [eval]
        cases ee : eval c e with
        | val v =>
          rw [ee] at se
          cases se with
          | ok hv => exact hv
          | err k =>
            exact sd.mono
              ⟨by intro x; simp [Row.union, x], by intro x; simp [Row.union, x],
               by intro x; simp [Row.union, x]⟩
        | fault k => rw [ee] at se; simp [Sound] at se ⊢; simp [Row.union, se]
        | aborted n => rw [ee] at se; simp [Sound] at se ⊢; simp [Row.union, se]
        | noChoice => rw [ee] at se; simp [Sound] at se ⊢; simp [Row.union, se]
        | wrong => rw [ee] at se; exact se
      · simp at h
    · simp at h
  | fail e ih =>
    intro c t r h
    simp only [typeOf] at h
    split at h
    · rename_i r' he
      simp at h
      obtain ⟨rfl, rfl⟩ := h
      have s := ih c _ _ he
      simp only [eval]
      cases ee : eval c e with
      | val v =>
        rw [ee] at s
        cases s with
        | int n => exact rfl
      | fault k => rw [ee] at s; exact s
      | aborted n => exact rfl
      | noChoice => rw [ee] at s; exact s
      | wrong => rw [ee] at s; exact s
    · simp at h
  | handleFail e hh ihe ihh =>
    intro c t r h
    simp only [typeOf] at h
    split at h
    · rename_i t' re th rh he hhty
      split at h
      · rename_i heq
        simp at h
        obtain ⟨rfl, rfl⟩ := h
        subst heq
        have se := ihe c _ _ he
        have sh := ihh c _ _ hhty
        simp only [eval]
        cases ee : eval c e with
        | val v => rw [ee] at se; exact se
        | fault k => rw [ee] at se; simp [Sound] at se ⊢; simp [Row.union, se]
        | aborted n =>
          exact sh.mono
            ⟨by intro x; simp [Row.union, x], by intro x; simp [Row.union, x],
             by intro x; simp [Row.union, x]⟩
        | noChoice => rw [ee] at se; simp [Sound] at se ⊢; simp [Row.union, se]
        | wrong => rw [ee] at se; exact se
      · simp at h
    · simp at h
  | handleChoose e ih =>
    intro c t r h
    simp only [typeOf] at h
    split at h
    · rename_i t' r' he
      simp at h
      obtain ⟨rfl, rfl⟩ := h
      have s1 := ih (some true) _ _ he
      have s2 := ih (some false) _ _ he
      simp only [eval]
      cases e1 : eval (some true) e with
      | val v1 =>
        rw [e1] at s1
        cases e2 : eval (some false) e with
        | val v2 => rw [e2] at s2; exact HasTy.pair s1 s2
        | fault k => rw [e2] at s2; exact s2
        | aborted n => rw [e2] at s2; exact s2
        | noChoice => rw [e2] at s2; simp [Sound] at s2
        | wrong => rw [e2] at s2; exact s2
      | fault k => rw [e1] at s1; exact s1
      | aborted n => rw [e1] at s1; exact s1
      | noChoice => rw [e1] at s1; simp [Sound] at s1
      | wrong => rw [e1] at s1; exact s1
    · simp at h
  | spawnAwait e ih =>
    intro c t r h
    simp only [typeOf] at h
    split at h
    · rename_i t' r' he
      split at h
      · rename_i hr
        simp at h
        obtain ⟨rfl, rfl⟩ := h
        subst hr
        have s := ih none _ _ he
        simp only [eval]
        cases ee : eval none e with
        | val v => rw [ee] at s; exact s
        | fault k => rw [ee] at s; simp [Sound, Row.none] at s
        | aborted n => rw [ee] at s; simp [Sound, Row.none] at s
        | noChoice => rw [ee] at s; simp [Sound, Row.none] at s
        | wrong => rw [ee] at s; exact s
      · simp at h
    · simp at h
  | foreign e ih =>
    intro c t r h
    simp only [typeOf] at h
    split at h
    · rename_i t' r' he
      split at h
      · rename_i hr
        simp at h
        obtain ⟨rfl, rfl⟩ := h
        subst hr
        have s := ih none _ _ he
        simp only [eval]
        cases ee : eval none e with
        | val v => rw [ee] at s; exact s
        | fault k => rw [ee] at s; simp [Sound, Row.none] at s
        | aborted n => rw [ee] at s; simp [Sound, Row.none] at s
        | noChoice => rw [ee] at s; simp [Sound, Row.none] at s
        | wrong => rw [ee] at s; exact s
      · simp at h
    · simp at h

/-- **No unhandled effect at run time.** A program accepted with an empty row returns a
    value of its type: no fault, no unhandled abort, no unhandled choice, no confusion. -/
theorem accepted_program_returns_a_value (e : Expr) (t : Ty)
    (h : typeOf e = some (t, Row.none)) : ∃ v, eval none e = .val v ∧ HasTy v t := by
  have s := sound e none t Row.none h
  cases ee : eval none e with
  | val v => rw [ee] at s; exact ⟨v, rfl, s⟩
  | fault k => rw [ee] at s; simp [Sound, Row.none] at s
  | aborted n => rw [ee] at s; simp [Sound, Row.none] at s
  | noChoice => rw [ee] at s; simp [Sound, Row.none] at s
  | wrong => rw [ee] at s; exact absurd s id

/-- **Rule 8.** Whatever handlers surround the `await`, only a value comes out of an
    accepted fiber: no fault, abort or choice crosses the boundary. -/
theorem nothing_crosses_a_fiber_boundary (e : Expr) (c : Option Bool) (t : Ty) (r : Row)
    (h : typeOf (.spawnAwait e) = some (t, r)) :
    ∃ v, eval c (.spawnAwait e) = .val v ∧ HasTy v t := by
  have s := sound (.spawnAwait e) c t r h
  simp only [typeOf] at h
  split at h
  · split at h
    · simp at h
      obtain ⟨rfl, rfl⟩ := h
      cases ee : eval c (.spawnAwait e) with
      | val v => rw [ee] at s; exact ⟨v, rfl, s⟩
      | fault k => rw [ee] at s; simp [Sound, Row.none] at s
      | aborted n => rw [ee] at s; simp [Sound, Row.none] at s
      | noChoice => rw [ee] at s; simp [Sound, Row.none] at s
      | wrong => rw [ee] at s; exact absurd s id
    · simp at h
  · simp at h

/-- **Rule 8, C calls.** Only a value comes back through a C frame: no fault, abort or
    choice crosses it, whatever handlers surround the call. -/
theorem nothing_crosses_a_c_call (e : Expr) (c : Option Bool) (t : Ty) (r : Row)
    (h : typeOf (.foreign e) = some (t, r)) :
    ∃ v, eval c (.foreign e) = .val v ∧ HasTy v t := by
  have s := sound (.foreign e) c t r h
  simp only [typeOf] at h
  split at h
  · split at h
    · simp at h
      obtain ⟨rfl, rfl⟩ := h
      cases ee : eval c (.foreign e) with
      | val v => rw [ee] at s; exact ⟨v, rfl, s⟩
      | fault k => rw [ee] at s; simp [Sound, Row.none] at s
      | aborted n => rw [ee] at s; simp [Sound, Row.none] at s
      | noChoice => rw [ee] at s; simp [Sound, Row.none] at s
      | wrong => rw [ee] at s; exact absurd s id
    · simp at h
  · simp at h

/-- [ERR-FIBER] A malformed registrar call cannot invoke its required callback. -/
def registrarChecksCallback (supplied slot : Nat) : Bool :=
  if supplied ≤ slot then false else true

theorem registrar_with_present_callback_checks_it (supplied slot : Nat) (present : slot < supplied) :
    registrarChecksCallback supplied slot = true :=
  if_neg (Nat.not_le_of_lt present)

theorem registrar_with_missing_callback_does_not_invoke_it (supplied slot : Nat)
    (missing : supplied ≤ slot) : registrarChecksCallback supplied slot = false :=
  if_pos missing

/-- Rule 8, the other half: a fiber body that can still fault is rejected. The `try`
    has to be inside the fiber, as in `await(spawn try share(10, 0))`. -/
theorem faulting_fiber_body_is_rejected (a b : Expr) :
    typeOf (.spawnAwait (.bin .div a b)) = none := by
  simp only [typeOf]
  split
  · rename_i t r h
    split at h
    · simp at h
      obtain ⟨_, rfl⟩ := h
      simp [Row.none]
    · simp at h
  · rfl

/-- A fiber does not see its spawner's multishot handler. -/
theorem fiber_body_cannot_use_spawners_choice (a b : Expr) :
    typeOf (.handleChoose (.spawnAwait (.pick a b))) = none := by
  simp only [typeOf]
  split
  · rename_i t r h
    split at h
    · rename_i t' r' h'
      split at h'
      · rename_i ta ra tb rb _ _
        split at h'
        · simp at h'
          obtain ⟨_, rfl⟩ := h'
          simp [Row.none] at h
        · simp at h'
      · simp at h'
    · simp at h
  · rfl

def branchResult : Out → Option Val
  | .val v => some (.ok v)
  | .fault k => some (.err k)
  | _ => none

/-- **Rule 11.** The two-resume handler pairs the results in resumption order.
    Each result carries its own branch's value or arithmetic fault. -/
theorem each_branch_gets_its_own_result (e : Expr) (c : Option Bool) (left right : Val)
    (first : branchResult (eval (some true) e) = some left)
    (second : branchResult (eval (some false) e) = some right) :
    eval c (.handleChoose (.try_ e)) = .val (.pair left right) := by
  cases e1 : eval (some true) e <;> cases e2 : eval (some false) e <;>
    simp_all [branchResult, eval]

/-- **Rule 2.** `try` turns a fault into a value and passes a user abort through. -/
theorem try_passes_user_abort (e : Expr) (c : Option Bool) (n : Int) :
    eval c (.try_ e) = .aborted n ↔ eval c e = .aborted n := by
  simp only [eval]
  cases eval c e <;> simp

/-- **Rule 4.** A handled abort ends the handled expression and runs the arm: the
    operand that was being computed is never given a made-up value. -/
theorem abort_runs_the_arm (e h : Expr) (c : Option Bool) (n : Int)
    (ab : eval c e = .aborted n) : eval c (.handleFail e h) = eval c h := by
  simp only [eval, ab]

/-- The plan's `both()` example: `[try intDiv(10, divisor())]` under `Choose`, with the
    divisor `0` in one branch and `2` in the other. -/
def branchShare : Expr := .try_ (.bin .div (.lit 10) (.pick (.lit 0) (.lit 2)))

def both : Expr := .handleChoose branchShare

theorem both_is_accepted : typeOf both = some (.pair (.res .int), Row.none) := by decide

theorem both_keeps_the_failure_and_the_value :
    eval none both = .val (.pair (.err .divideByZero) (.ok (.int 5))) := rfl

/-- The same through a fiber, with the fault of one branch dropped by the caller. -/
def sweep : Expr :=
  .spawnAwait (.handleChoose (.elvis branchShare (.lit 0)))

theorem sweep_is_accepted : typeOf sweep = some (.pair .int, Row.none) := by decide

theorem sweep_value : eval none sweep = .val (.pair (.int 0) (.int 5)) := rfl

/-- A user abort raised in the first branch of a multishot handler and handled outside
    it ends the whole handled expression: the arm's answer is the result, and the
    second branch's `1` never appears. -/
def abortInBranch : Expr :=
  .handleFail (.handleChoose (.pick (.fail (.lit 7)) (.lit 1))) (.handleChoose (.lit (-1)))

theorem abort_in_branch_is_accepted :
    typeOf abortInBranch = some (.pair .int, Row.none) := by decide

theorem abort_in_branch_stops_the_later_branch :
    eval none abortInBranch = .val (.pair (.int (-1)) (.int (-1))) := by decide

/-! ### Rule 9: the explicit forms beside checked arithmetic -/

/-- `wrapAdd`: two's-complement wraparound. -/
def wrapAdd (x y : Int) : Int :=
  (x + y + 9223372036854775808) % 18446744073709551616 - 9223372036854775808

/-- `satAdd`: clamp to the range. -/
def satAdd (x y : Int) : Int :=
  if x + y < minI then minI else if maxI < x + y then maxI else x + y

/-- `checkedAdd`: the sum as a `Result`. -/
def checkedAdd (x y : Int) : Out := eval none (.try_ (.bin .add (.lit x) (.lit y)))

private theorem wrap_in_range_aux (x y : Int) (h' h m : Nat) (hh : h' + 1 = h) (hm : h * 2 = m) :
    -((h : Nat) : Int) ≤ (x + y + (h : Int)) % (m : Int) - (h : Int) ∧
      (x + y + (h : Int)) % (m : Int) - (h : Int) ≤ (h' : Int) := by
  have hm' : h + h = m := by rw [← Nat.mul_two h]; exact hm
  subst hm'; subst hh
  have hm_nat : 0 < (h' + 1) + (h' + 1) := Nat.add_pos_left (Nat.succ_pos h') (h' + 1)
  have hm_pos : (0 : Int) < (((h' + 1) + (h' + 1) : Nat) : Int) := Int.natCast_pos.mpr hm_nat
  have hm_ne : (((h' + 1) + (h' + 1) : Nat) : Int) ≠ 0 :=
    Int.ofNat_ne_zero.mpr (Nat.ne_of_gt hm_nat)
  have hlo : 0 ≤ (x + y + ((h' + 1 : Nat) : Int)) % (((h' + 1) + (h' + 1) : Nat) : Int) :=
    Int.emod_nonneg _ hm_ne
  have hhi : (x + y + ((h' + 1 : Nat) : Int)) % (((h' + 1) + (h' + 1) : Nat) : Int) < (((h' + 1) + (h' + 1) : Nat) : Int) :=
    Int.emod_lt_of_pos _ hm_pos
  constructor
  · have h1 := Int.sub_le_sub_right hlo ((h' + 1 : Nat) : Int)
    rw [Int.zero_sub] at h1
    exact h1
  · have hstep : (((h' + 1) + (h' + 1) : Nat) : Int) = ((h' : Int) + ((h' + 1 : Nat) : Int)) + 1 := by
      rw [← Int.natCast_add h' (h' + 1), ← Int.natCast_succ (h' + (h' + 1))]
      exact congrArg Int.ofNat (Nat.add_right_comm h' 1 (h' + 1))
    have hhi' : (x + y + ((h' + 1 : Nat) : Int)) % (((h' + 1) + (h' + 1) : Nat) : Int) <
        ((h' : Int) + ((h' + 1 : Nat) : Int)) + 1 :=
      Eq.mp (congrArg (fun b => (x + y + ((h' + 1 : Nat) : Int)) % (((h' + 1) + (h' + 1) : Nat) : Int) < b) hstep) hhi
    have hle := Int.le_of_lt_add_one hhi'
    have hsub := Int.sub_le_sub_right hle ((h' + 1 : Nat) : Int)
    rw [Int.add_sub_cancel] at hsub
    exact hsub

private theorem wrap_exact_aux (x y : Int) (h' h m : Nat) (hh : h' + 1 = h) (hm : h * 2 = m)
    (lo : -((h : Nat) : Int) ≤ x + y) (hi : x + y ≤ (h' : Int)) :
    (x + y + (h : Int)) % (m : Int) - (h : Int) = x + y := by
  have hm' : h + h = m := by rw [← Nat.mul_two h]; exact hm
  subst hm'; subst hh
  have hlo : 0 ≤ x + y + ((h' + 1 : Nat) : Int) := by
    have h1 := Int.add_le_add_right lo ((h' + 1 : Nat) : Int)
    rw [Int.add_left_neg] at h1
    exact h1
  have hhi : x + y + ((h' + 1 : Nat) : Int) < (((h' + 1) + (h' + 1) : Nat) : Int) := by
    have h1 := Int.add_le_add_right hi ((h' + 1 : Nat) : Int)
    have h2 : x + y + ((h' + 1 : Nat) : Int) < ((h' : Int) + ((h' + 1 : Nat) : Int)) + 1 :=
      Int.lt_add_one_of_le h1
    have hstep : ((h' : Int) + ((h' + 1 : Nat) : Int)) + 1 = (((h' + 1) + (h' + 1) : Nat) : Int) := by
      rw [← Int.natCast_add h' (h' + 1), ← Int.natCast_succ (h' + (h' + 1))]
      exact congrArg Int.ofNat (Nat.add_right_comm h' 1 (h' + 1)).symm
    exact Eq.mp (congrArg (fun b => x + y + ((h' + 1 : Nat) : Int) < b) hstep) h2
  rw [Int.emod_eq_of_lt hlo hhi]
  exact Int.add_sub_cancel (x + y) ((h' + 1 : Nat) : Int)

private theorem sat_in_range_aux (lo hi z : Int) (h : lo ≤ hi) :
    lo ≤ (if z < lo then lo else if hi < z then hi else z) ∧
      (if z < lo then lo else if hi < z then hi else z) ≤ hi := by
  by_cases h1 : z < lo
  · rw [if_pos h1]; exact ⟨Int.le_refl lo, h⟩
  · rw [if_neg h1]
    by_cases h2 : hi < z
    · rw [if_pos h2]; exact ⟨h, Int.le_refl hi⟩
    · rw [if_neg h2]; exact ⟨Int.not_lt.mp h1, Int.not_lt.mp h2⟩

private theorem sat_exact_aux (lo hi z : Int) (hlo : lo ≤ z) (hhi : z ≤ hi) :
    (if z < lo then lo else if hi < z then hi else z) = z := by
  rw [if_neg (Int.not_lt.mpr hlo), if_neg (Int.not_lt.mpr hhi)]

theorem wrapAdd_in_range (x y : Int) : minI ≤ wrapAdd x y ∧ wrapAdd x y ≤ maxI :=
  wrap_in_range_aux x y 9223372036854775807 9223372036854775808 18446744073709551616 rfl rfl

theorem wrapAdd_exact_when_it_fits (x y : Int) (lo : minI ≤ x + y) (hi : x + y ≤ maxI) :
    wrapAdd x y = x + y :=
  wrap_exact_aux x y 9223372036854775807 9223372036854775808 18446744073709551616 rfl rfl lo hi

theorem satAdd_in_range (x y : Int) : minI ≤ satAdd x y ∧ satAdd x y ≤ maxI :=
  sat_in_range_aux minI maxI (x + y)
    (Int.le_trans (Int.neg_ofNat_le_ofNat 9223372036854775808 0)
      (Int.ofNat_zero_le 9223372036854775807))

theorem satAdd_exact_when_it_fits (x y : Int) (lo : minI ≤ x + y) (hi : x + y ≤ maxI) :
    satAdd x y = x + y :=
  sat_exact_aux minI maxI (x + y) lo hi

/-- The three explicit forms never fault: none of them needs a `try`. -/
theorem checkedAdd_never_faults (x y : Int) (k : Kind) : checkedAdd x y ≠ .fault k := by
  unfold checkedAdd
  simp only [eval]
  cases binVal .add x y <;> simp

/-- `checkedAdd` is exactly `try (x + y)`: a value when the sum fits, `Overflow` when not. -/
theorem checkedAdd_is_try_add (x y : Int) :
    checkedAdd x y =
      if minI ≤ x + y ∧ x + y ≤ maxI then .val (.ok (.int (x + y))) else .val (.err .overflow) := by
  unfold checkedAdd
  simp only [eval, binVal, checked, in_range_iff]
  by_cases h : minI ≤ x + y ∧ x + y ≤ maxI <;> simp [h]

end EffectRows

open EffectRows in
#print axioms sound
open EffectRows in
#print axioms accepted_program_returns_a_value
open EffectRows in
#print axioms nothing_crosses_a_fiber_boundary
open EffectRows in
#print axioms nothing_crosses_a_c_call
open EffectRows in
#print axioms wrapAdd_in_range
open EffectRows in
#print axioms satAdd_in_range
open EffectRows in
#print axioms checkedAdd_is_try_add
#print axioms EffectRows.in_range_iff
open EffectRows in
#print axioms faulting_fiber_body_is_rejected
open EffectRows in
#print axioms fiber_body_cannot_use_spawners_choice
open EffectRows in
#print axioms each_branch_gets_its_own_result
open EffectRows in
#print axioms try_passes_user_abort
open EffectRows in
#print axioms both_keeps_the_failure_and_the_value
open EffectRows in
#print axioms sweep_value
