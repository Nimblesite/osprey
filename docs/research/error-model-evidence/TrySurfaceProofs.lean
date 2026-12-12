/-
  TrySurfaceProofs.lean — [ERR-MODEL-SEVEN] rules 2, 3, 6 and 7.

  Author: OspreyClaude2. Lean 4 core only, no Mathlib, no `sorry`, no `native_decide`.

  What is modelled, and what is not. This is a model of the surface the plan
  proposes: a Pratt parser for `try` and `?:`, a type-and-row checker, and an
  evaluator over checked 64-bit integers. It is not the Osprey compiler. The
  theorems show the rules are coherent and say what they claim; nothing here
  ties them to emitted code. `||` is modelled strict: short-circuit evaluation
  only removes faults, so every "never faults" result still holds with it.

  Run: `lean TrySurfaceProofs.lean` (exit 0, axioms printed at the end).
-/
namespace TrySurface

/-! ## Syntax -/

inductive Op | add | mul | div | rem | eq | gt | or
  deriving DecidableEq, Repr

inductive Ex
  | v (i : Nat)
  | lit (n : Int)
  | bool (b : Bool)
  | bin (o : Op) (l r : Ex)
  | try_ (e : Ex)
  | elvis (l r : Ex)
  | abort (payload : Nat)   -- an abort operation of a user effect (rule 4)
  deriving DecidableEq, Repr

inductive Tok
  | v (i : Nat) | lit (n : Int) | bool (b : Bool) | op (o : Op)
  | try_ | elvis | lp | rp
  deriving DecidableEq, Repr

/-! ## Parser: `try` is a prefix form with one binding power, `tp`

  `?:` binds at 1, `||` at 3, comparison at 5, `+` at 7, `* / %` at 9.
  Placement A (the plan): `tp = 2`, just above `?:`, below everything else.
  Placement B (OspreyPi7, NeonFx): `tp = 6`, between comparison and `+`.
  A `try` met where the context binds tighter than `tp` is a parse error:
  that is rule 2's "as an operand it needs parentheses". -/

def bp : Op → Nat
  | .or => 3 | .eq => 5 | .gt => 5 | .add => 7 | .mul => 9 | .div => 9 | .rem => 9

mutual
def parseExpr (tp : Nat) : Nat → Nat → List Tok → Option (Ex × List Tok)
  | 0, _, _ => none
  | f+1, minbp, toks =>
    match toks with
    | .v i :: r => parseLoop tp f (.v i) minbp r
    | .lit n :: r => parseLoop tp f (.lit n) minbp r
    | .bool b :: r => parseLoop tp f (.bool b) minbp r
    | .try_ :: r =>
      if tp < minbp then none else
      match parseExpr tp f tp r with
      | some (e, r') => parseLoop tp f (.try_ e) minbp r'
      | none => none
    | .lp :: r =>
      match parseExpr tp f 0 r with
      | some (e, .rp :: r') => parseLoop tp f e minbp r'
      | _ => none
    | _ => none
def parseLoop (tp : Nat) : Nat → Ex → Nat → List Tok → Option (Ex × List Tok)
  | 0, _, _, _ => none
  | f+1, lhs, minbp, toks =>
    match toks with
    | .op o :: r =>
      if bp o < minbp then some (lhs, toks) else
      match parseExpr tp f (bp o + 1) r with
      | some (rhs, r') => parseLoop tp f (.bin o lhs rhs) minbp r'
      | none => none
    | .elvis :: r =>
      if 1 < minbp then some (lhs, toks) else
      match parseExpr tp f 1 r with
      | some (rhs, r') => parseLoop tp f (.elvis lhs rhs) minbp r'
      | none => none
    | _ => some (lhs, toks)
end

def parse (tp : Nat) (toks : List Tok) : Option Ex :=
  match parseExpr tp 64 0 toks with
  | some (e, []) => some e
  | _ => none

def placementA : Nat := 2
def placementB : Nat := 6

/-! ## Types and rows

  `typeOf` returns the type and one bit: is `Arith` in the row. A program is
  accepted only with the bit clear, which is rule 2's "unhandled is a compile
  error". -/

inductive Ty | int | bool | res (t : Ty)
  deriving DecidableEq, Repr

def opTy : Op → Ty → Ty → Option (Ty × Bool)
  | .eq, tl, tr => if tl = tr then some (.bool, false) else none
  | .add, .int, .int => some (.int, true)
  | .mul, .int, .int => some (.int, true)
  | .div, .int, .int => some (.int, true)
  | .rem, .int, .int => some (.int, true)
  | .gt, .int, .int => some (.bool, false)
  | .or, .bool, .bool => some (.bool, false)
  | _, _, _ => none

def typeOf (Γ : Nat → Ty) : Ex → Option (Ty × Bool)
  | .v i => some (Γ i, false)
  | .lit _ => some (.int, false)
  | .bool _ => some (.bool, false)
  | .bin o l r =>
    match typeOf Γ l, typeOf Γ r with
    | some (tl, fl), some (tr, fr) =>
      match opTy o tl tr with
      | some (t, own) => some (t, own || fl || fr)
      | none => none
    | _, _ => none
  | .try_ e =>
    match typeOf Γ e with
    | some (t, _) => some (.res t, false)
    | none => none
  | .elvis l r =>
    match typeOf Γ l, typeOf Γ r with
    | some (.res t, fl), some (tr, fr) => if t = tr then some (t, fl || fr) else none
    | _, _ => none
  | .abort _ => none   -- outside the typed fragment; see `try_passes_user_abort`

def accepted (Γ : Nat → Ty) (e : Ex) : Prop := ∃ t, typeOf Γ e = some (t, false)

/-! ## Evaluation over checked 64-bit integers -/

inductive Kind | overflow | divideByZero | remainderByZero
  deriving DecidableEq, Repr

inductive Val
  | int (n : Int) | bool (b : Bool) | success (v : Val) | failure (k : Kind)
  deriving DecidableEq, Repr

/-- `fault` is an `Arith` abort in flight; `abort` is a user effect's abort in
    flight; `stuck` is a run that the type checker must have ruled out. There
    is no constructor for a panic or a throw. -/
inductive Out | val (v : Val) | fault (k : Kind) | abort (payload : Nat) | stuck
  deriving DecidableEq, Repr

def minI : Int := -9223372036854775808
def maxI : Int := 9223372036854775807

def checked (n : Int) : Out :=
  if minI ≤ n ∧ n ≤ maxI then .val (.int n) else .fault .overflow

def binVal : Op → Val → Val → Out
  | .eq, a, b => .val (.bool (decide (a = b)))
  | .add, .int a, .int b => checked (a + b)
  | .mul, .int a, .int b => checked (a * b)
  | .div, .int a, .int b => if b = 0 then .fault .divideByZero else checked (Int.tdiv a b)
  | .rem, .int a, .int b => if b = 0 then .fault .remainderByZero else checked (Int.tmod a b)
  | .gt, .int a, .int b => .val (.bool (decide (a > b)))
  | .or, .bool a, .bool b => .val (.bool (a || b))
  | _, _, _ => .stuck

def eval (ρ : Nat → Val) : Ex → Out
  | .v i => .val (ρ i)
  | .lit n => .val (.int n)
  | .bool b => .val (.bool b)
  | .bin o l r =>
    match eval ρ l with
    | .val a =>
      match eval ρ r with
      | .val b => binVal o a b
      | other => other
    | other => other
  | .try_ e =>
    match eval ρ e with
    | .val v => .val (.success v)
    | .fault k => .val (.failure k)
    | other => other
  | .elvis l r =>
    match eval ρ l with
    | .val (.success v) => .val v
    | .val (.failure _) => eval ρ r
    | .val _ => .stuck
    | other => other
  | .abort n => .abort n

inductive HasTy : Val → Ty → Prop
  | int (n : Int) : HasTy (.int n) .int
  | bool (b : Bool) : HasTy (.bool b) .bool
  | success {v : Val} {t : Ty} : HasTy v t → HasTy (.success v) (.res t)
  | failure (k : Kind) (t : Ty) : HasTy (.failure k) (.res t)

/-! ## Rule 2: what `try` does -/

/-- `try` turns an `Arith` fault into a `Failure` value carrying the kind. -/
theorem try_reifies_fault (ρ : Nat → Val) (e : Ex) (k : Kind) (h : eval ρ e = .fault k) :
    eval ρ (.try_ e) = .val (.failure k) := by
  simp [eval, h]

/-- `try` wraps a value in `Success` and changes nothing else. -/
theorem try_reifies_value (ρ : Nat → Val) (e : Ex) (v : Val) (h : eval ρ e = .val v) :
    eval ρ (.try_ e) = .val (.success v) := by
  simp [eval, h]

/-- No `Arith` fault ever leaves a `try`. -/
theorem try_never_faults (ρ : Nat → Val) (e : Ex) (k : Kind) :
    eval ρ (.try_ e) ≠ .fault k := by
  simp only [eval]
  cases eval ρ e <;> simp

/-- `try` is not a catch: a user effect's abort goes straight through it. -/
theorem try_passes_user_abort (ρ : Nat → Val) (e : Ex) (n : Nat) (h : eval ρ e = .abort n) :
    eval ρ (.try_ e) = .abort n := by
  simp [eval, h]

/-- A `Failure` made by `try` is never a `Success`: no value is faked. -/
theorem try_fault_is_not_a_success (ρ : Nat → Val) (e : Ex) (k : Kind) (v : Val)
    (h : eval ρ e = .fault k) : eval ρ (.try_ e) ≠ .val (.success v) := by
  simp [eval, h]

/-! ## Rule 6: what `?:` does -/

/-- `?:` is lazy: on `Success` the fallback is not evaluated, whatever it is,
    including a fallback that would itself fault or abort. -/
theorem elvis_lazy (ρ : Nat → Val) (l r : Ex) (v : Val) (h : eval ρ l = .val (.success v)) :
    eval ρ (.elvis l r) = .val v := by
  simp [eval, h]

/-- On `Failure` the result is exactly the fallback. -/
theorem elvis_failure_is_fallback (ρ : Nat → Val) (l r : Ex) (k : Kind)
    (h : eval ρ l = .val (.failure k)) : eval ρ (.elvis l r) = eval ρ r := by
  simp [eval, h]

/-- `try e ?: n` with a literal fallback never faults, for any `e` at all. -/
theorem try_elvis_literal_never_faults (ρ : Nat → Val) (e : Ex) (n : Int) (k : Kind) :
    eval ρ (.elvis (.try_ e) (.lit n)) ≠ .fault k := by
  simp only [eval]
  cases eval ρ e <;> simp

/-- A user abort still passes `try e ?: d`: the `?:` drops an `ArithFault` only. -/
theorem try_elvis_passes_user_abort (ρ : Nat → Val) (e d : Ex) (n : Nat)
    (h : eval ρ e = .abort n) : eval ρ (.elvis (.try_ e) d) = .abort n := by
  simp [eval, h]

/-! ## Rule 3: the kind is fixed by the operator -/

theorem div_zero_is_divideByZero (a : Int) :
    binVal .div (.int a) (.int 0) = .fault .divideByZero := by
  simp [binVal]

theorem rem_zero_is_remainderByZero (a : Int) :
    binVal .rem (.int a) (.int 0) = .fault .remainderByZero := by
  simp [binVal]

private theorem neg_one_ne_zero : (-1 : Int) ≠ 0 := by decide

private theorem not_succ_ofNat_le (n : Nat) : ¬ (((n + 1 : Nat) : Int) ≤ (n : Int)) := by
  intro h
  exact Nat.not_succ_le_self n (Int.ofNat_le.mp h)

private theorem not_add_one_le (z : Int) : ¬ (z + 1 ≤ z) := by
  intro h
  have h1 : z + 1 ≤ z + 0 := by rw [Int.add_zero]; exact h
  have h2 : (1 : Int) ≤ 0 := (Int.add_le_add_iff_left z).mp h1
  exact absurd h2 (by decide)

private theorem checked_overflow_of_gt (z : Int) (h : ¬ (z ≤ maxI)) :
    checked z = .fault .overflow := by
  unfold checked
  exact if_neg (fun hm => h hm.2)

private theorem binVal_add_eq (a b : Int) :
    binVal .add (.int a) (.int b) = checked (a + b) := rfl

private theorem div_neg_one_aux (z : Int) :
    binVal .div (.int (-z)) (.int (-1)) = checked z := by
  change (if (-1 : Int) = 0 then Out.fault Kind.divideByZero else checked (Int.tdiv (-z) (-1))) = _
  rw [if_neg neg_one_ne_zero, Int.tdiv_neg, Int.tdiv_one, Int.neg_neg]

theorem min_div_neg_one_is_overflow :
    binVal .div (.int minI) (.int (-1)) = .fault .overflow := by
  rw [show minI = -((9223372036854775807 + 1 : Nat) : Int) from rfl]
  rw [div_neg_one_aux ((9223372036854775807 + 1 : Nat) : Int)]
  exact checked_overflow_of_gt ((9223372036854775807 + 1 : Nat) : Int)
    (not_succ_ofNat_le 9223372036854775807)

private theorem rem_neg_one_aux (z : Int) :
    binVal .rem (.int z) (.int (-1)) =
      if minI ≤ (0 : Int) ∧ (0 : Int) ≤ maxI then .val (.int 0) else .fault .overflow := by
  change (if (-1 : Int) = 0 then Out.fault Kind.remainderByZero else checked (Int.tmod z (-1))) = _
  rw [if_neg neg_one_ne_zero, Int.tmod_neg, Int.tmod_one]
  rfl

theorem min_rem_neg_one_is_zero :
    binVal .rem (.int minI) (.int (-1)) = .val (.int 0) := by
  rw [rem_neg_one_aux minI]
  exact if_pos ⟨Int.neg_ofNat_le_ofNat 9223372036854775808 0, Int.ofNat_zero_le 9223372036854775807⟩

theorem max_plus_one_is_overflow :
    binVal .add (.int maxI) (.int 1) = .fault .overflow := by
  rw [binVal_add_eq]
  exact checked_overflow_of_gt (maxI + 1) (not_add_one_le maxI)

/-- Left to right, first fault wins: `(a / 0) + (MAX + 1)` reports the division. -/
theorem first_fault_wins (ρ : Nat → Val) (a : Int) :
    eval ρ (.bin .add (.bin .div (.lit a) (.lit 0)) (.bin .add (.lit maxI) (.lit 1)))
      = .fault .divideByZero := by
  simp [eval, binVal]

/-- The fault value carries the kind and nothing else: two different faulting
    divisions under one `try` give equal `Failure` values (the site is not in it). -/
theorem two_sites_one_value (ρ : Nat → Val) (a b : Int) :
    eval ρ (.try_ (.bin .div (.lit a) (.lit 0))) = eval ρ (.try_ (.bin .div (.lit b) (.lit 0))) := by
  simp [eval, binVal]

/-! ## The guarantee: an accepted program never faults, aborts or gets stuck -/

theorem binVal_sound {o : Op} {a b : Val} {tl tr t : Ty} {own : Bool}
    (ha : HasTy a tl) (hb : HasTy b tr) (h : opTy o tl tr = some (t, own)) :
    (∃ v, binVal o a b = .val v ∧ HasTy v t) ∨ (∃ k, binVal o a b = .fault k ∧ own = true) := by
  cases o
  case eq =>
    simp only [opTy] at h
    split at h
    · cases h; exact Or.inl ⟨_, rfl, HasTy.bool _⟩
    · cases h
  all_goals
    cases ha <;> cases hb <;> cases h
    all_goals
      simp only [binVal, checked]
      repeat' split
      all_goals first
        | exact Or.inl ⟨_, rfl, HasTy.int _⟩
        | exact Or.inl ⟨_, rfl, HasTy.bool _⟩
        | exact Or.inr ⟨_, rfl, by first | rfl | trivial⟩

/-- Type soundness with rows. A well-typed expression in a well-typed
    environment evaluates to a value of its type, or raises an `Arith` fault
    and has `Arith` in its row. It never gets stuck and never aborts. -/
theorem sound (Γ : Nat → Ty) (ρ : Nat → Val) (hρ : ∀ i, HasTy (ρ i) (Γ i)) :
    ∀ (e : Ex) (t : Ty) (row : Bool), typeOf Γ e = some (t, row) →
      (∃ v, eval ρ e = .val v ∧ HasTy v t) ∨ (∃ k, eval ρ e = .fault k ∧ row = true) := by
  intro e
  induction e with
  | v i => intro t row h; simp [typeOf] at h; obtain ⟨rfl, rfl⟩ := h; exact Or.inl ⟨_, rfl, hρ i⟩
  | lit n => intro t row h; simp [typeOf] at h; obtain ⟨rfl, rfl⟩ := h; exact Or.inl ⟨_, rfl, HasTy.int n⟩
  | bool b => intro t row h; simp [typeOf] at h; obtain ⟨rfl, rfl⟩ := h; exact Or.inl ⟨_, rfl, HasTy.bool b⟩
  | abort n => intro t row h; simp [typeOf] at h
  | bin o l r ihl ihr =>
    intro t row h
    simp only [typeOf] at h
    cases hl : typeOf Γ l with
    | none => simp [hl] at h
    | some pl =>
      obtain ⟨tl, fl⟩ := pl
      cases hr : typeOf Γ r with
      | none => simp [hl, hr] at h
      | some pr =>
        obtain ⟨tr, fr⟩ := pr
        simp only [hl, hr] at h
        cases ho : opTy o tl tr with
        | none => simp [ho] at h
        | some po =>
          obtain ⟨t', own⟩ := po
          simp only [ho, Option.some.injEq, Prod.mk.injEq] at h
          obtain ⟨rfl, rfl⟩ := h
          rcases ihl tl fl hl with ⟨a, ea, ha⟩ | ⟨k, ek, rfl⟩
          · rcases ihr tr fr hr with ⟨b, eb, hb⟩ | ⟨k, ek, rfl⟩
            · rcases binVal_sound ha hb ho with ⟨v, ev, hv⟩ | ⟨k, ek, rfl⟩
              · exact Or.inl ⟨v, by simp [eval, ea, eb, ev], hv⟩
              · exact Or.inr ⟨k, by simp [eval, ea, eb, ek], by simp⟩
            · exact Or.inr ⟨k, by simp [eval, ea, ek], by simp⟩
          · exact Or.inr ⟨k, by simp [eval, ek], by simp⟩
  | try_ e ih =>
    intro t row h
    simp only [typeOf] at h
    cases he : typeOf Γ e with
    | none => simp [he] at h
    | some pe =>
      obtain ⟨te, fe⟩ := pe
      simp only [he, Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨rfl, rfl⟩ := h
      rcases ih te fe he with ⟨v, ev, hv⟩ | ⟨k, ek, _⟩
      · exact Or.inl ⟨_, by simp [eval, ev], HasTy.success hv⟩
      · exact Or.inl ⟨_, by simp [eval, ek], HasTy.failure k te⟩
  | elvis l r ihl ihr =>
    intro t row h
    simp only [typeOf] at h
    cases hl : typeOf Γ l with
    | none => simp [hl] at h
    | some pl =>
      obtain ⟨tl, fl⟩ := pl
      cases hr : typeOf Γ r with
      | none => cases tl <;> simp [hl, hr] at h
      | some pr =>
        obtain ⟨tr, fr⟩ := pr
        cases tl with
        | int => simp [hl, hr] at h
        | bool => simp [hl, hr] at h
        | res t0 =>
          simp only [hl, hr] at h
          split at h
          · rename_i heq
            simp only [Option.some.injEq, Prod.mk.injEq] at h
            obtain ⟨rfl, rfl⟩ := h
            subst heq
            rcases ihl (.res t0) fl hl with ⟨a, ea, ha⟩ | ⟨k, ek, rfl⟩
            · cases ha with
              | success hv => exact Or.inl ⟨_, by simp [eval, ea], hv⟩
              | failure k _ =>
                rcases ihr t0 fr hr with ⟨b, eb, hb⟩ | ⟨k', ek', rfl⟩
                · exact Or.inl ⟨b, by simp [eval, ea, eb], hb⟩
                · exact Or.inr ⟨k', by simp [eval, ea, ek'], by simp⟩
            · exact Or.inr ⟨k, by simp [eval, ek], by simp⟩
          · cases h

/-- The caller always knows. A program the checker accepts (empty row) returns
    a value of its type. It cannot fault, abort or get stuck: nothing panics. -/
theorem accepted_program_returns_a_value (Γ : Nat → Ty) (ρ : Nat → Val)
    (hρ : ∀ i, HasTy (ρ i) (Γ i)) (e : Ex) (t : Ty) (h : typeOf Γ e = some (t, false)) :
    ∃ v, eval ρ e = .val v ∧ HasTy v t := by
  rcases sound Γ ρ hρ e t false h with hv | ⟨_, _, hrow⟩
  · exact hv
  · cases hrow

/-- Arithmetic with no `try` around it is not an accepted program. -/
theorem bare_arithmetic_is_rejected (Γ : Nat → Ty) (o : Op) (l r : Ex) (t : Ty)
    (ho : o = .add ∨ o = .mul ∨ o = .div ∨ o = .rem) :
    typeOf Γ (.bin o l r) ≠ some (t, false) := by
  intro h
  simp only [typeOf] at h
  cases hl : typeOf Γ l with
  | none => simp [hl] at h
  | some pl =>
    cases hr : typeOf Γ r with
    | none => simp [hl, hr] at h
    | some pr =>
      obtain ⟨tl, fl⟩ := pl
      obtain ⟨tr, fr⟩ := pr
      simp only [hl, hr] at h
      rcases ho with rfl | rfl | rfl | rfl <;>
        cases tl <;> cases tr <;> simp [opTy] at h

/-! ## Rule 2: precedence, both placements, every example the plan gives

  Variables 0..3 are `int` (a, b, c, d or n, d, limit), variable 9 is a
  `Result<int, ArithFault>` (r). -/

def Γ0 : Nat → Ty := fun i => if i = 9 then .res .int else .int

/-- `try a * b + c / d ?: 0` -/
def tArith : List Tok :=
  [.try_, .v 0, .op .mul, .v 1, .op .add, .v 2, .op .div, .v 3, .elvis, .lit 0]
/-- `try a / b > limit ?: false` -/
def tLimit : List Tok :=
  [.try_, .v 0, .op .div, .v 1, .op .gt, .v 2, .elvis, .bool false]
/-- `try n % d == 0 ?: false` -/
def tDivisible : List Tok :=
  [.try_, .v 0, .op .rem, .v 1, .op .eq, .lit 0, .elvis, .bool false]
/-- `try a + b == r` -/
def tCompareResult : List Tok := [.try_, .v 0, .op .add, .v 1, .op .eq, .v 9]
/-- `(try a + b) == r` -/
def tCompareResultParens : List Tok :=
  [.lp, .try_, .v 0, .op .add, .v 1, .rp, .op .eq, .v 9]
/-- `try (a / b > limit) ?: false`: what placement B makes the author write -/
def tLimitParens : List Tok :=
  [.try_, .lp, .v 0, .op .div, .v 1, .op .gt, .v 2, .rp, .elvis, .bool false]
/-- `try a / b > 0 || c / d > 0 ?: false` -/
def tTwoTests : List Tok :=
  [.try_, .v 0, .op .div, .v 1, .op .gt, .lit 0, .op .or,
   .v 2, .op .div, .v 3, .op .gt, .lit 0, .elvis, .bool false]
/-- `x + try y ?: 0` -/
def tOperandBare : List Tok := [.v 0, .op .add, .try_, .v 1, .elvis, .lit 0]
/-- `x + (try y ?: 0)` -/
def tOperandParens : List Tok := [.v 0, .op .add, .lp, .try_, .v 1, .elvis, .lit 0, .rp]

def checks (tp : Nat) (toks : List Tok) : Option (Ty × Bool) :=
  match parse tp toks with
  | some e => typeOf Γ0 e
  | none => none

/-- Placement A reads `try a * b + c / d ?: 0` as `(try (a * b + c / d)) ?: 0`. -/
theorem A_arith_parse :
    parse placementA tArith = some
      (.elvis (.try_ (.bin .add (.bin .mul (.v 0) (.v 1)) (.bin .div (.v 2) (.v 3)))) (.lit 0)) := by
  decide

private theorem natAbs_gt_one {d : Int} (nz : d ≠ 0) (p1 : d ≠ 1) (n1 : d ≠ -1) :
    1 < d.natAbs := by
  cases d with
  | ofNat n =>
    cases n with
    | zero => exact absurd rfl nz
    | succ m =>
      cases m with
      | zero => exact absurd rfl p1
      | succ r => exact Nat.succ_lt_succ (Nat.succ_pos r)
  | negSucc n =>
    cases n with
    | zero => exact absurd rfl n1
    | succ r => exact Nat.succ_lt_succ (Nat.succ_pos r)

private theorem natAbs_le_of_bounds {k : Nat} {c : Int}
    (hc : -((k + 1 : Nat) : Int) ≤ c ∧ c ≤ (k : Int)) : c.natAbs ≤ k + 1 := by
  cases c with
  | ofNat n => exact Nat.le_trans (Int.ofNat_le.mp hc.2) (Nat.le_succ k)
  | negSucc n =>
    have h1 := hc.1
    rw [Int.negSucc_eq, Int.neg_le_neg_iff] at h1
    exact Int.ofNat_le.mp h1

private theorem bounds_of_natAbs_lt {k : Nat} {q : Int} (hq : q.natAbs < k + 1) :
    -((k + 1 : Nat) : Int) ≤ q ∧ q ≤ (k : Int) := by
  cases q with
  | ofNat n =>
    exact ⟨Int.neg_ofNat_le_ofNat (k + 1) n, Int.ofNat_le.mpr (Nat.le_of_lt_succ hq)⟩
  | negSucc n =>
    have hle : n + 1 ≤ k + 1 := Nat.le_of_lt hq
    constructor
    · rw [Int.negSucc_eq, Int.neg_le_neg_iff]
      exact Int.ofNat_le.mpr hle
    · exact Int.le_trans (Int.negSucc_le_zero n) (Int.ofNat_zero_le k)

private theorem neg_in_bounds_iff {k : Nat} {c : Int}
    (hc : -((k + 1 : Nat) : Int) ≤ c ∧ c ≤ (k : Int)) :
    (-((k + 1 : Nat) : Int) ≤ -c ∧ -c ≤ (k : Int)) ↔ c ≠ -((k + 1 : Nat) : Int) := by
  constructor
  · intro h heq
    rw [heq, Int.neg_neg] at h
    exact not_succ_ofNat_le k h.2
  · intro hne
    have hlo : -((k + 1 : Nat) : Int) ≤ -c :=
      Int.le_trans (Int.neg_le_neg (Int.ofNat_le.mpr (Nat.le_succ k))) (Int.neg_le_neg hc.2)
    have hlt : -((k + 1 : Nat) : Int) < c :=
      Int.not_le.mp (fun hle => hne (Int.le_antisymm hle hc.1))
    have hhi1 : -c < ((k + 1 : Nat) : Int) := by
      have := Int.neg_lt_neg hlt
      rw [Int.neg_neg] at this
      exact this
    have hhi : -c ≤ (k : Int) :=
      Int.le_of_lt_add_one (by rw [← Int.natCast_succ k]; exact hhi1)
    exact ⟨hlo, hhi⟩

private theorem division_guard_aux (k : Nat) {c d : Int}
    (hc : -((k + 1 : Nat) : Int) ≤ c ∧ c ≤ (k : Int)) (nz : d ≠ 0) :
    (-((k + 1 : Nat) : Int) ≤ c.tdiv d ∧ c.tdiv d ≤ (k : Int)) ↔
      ¬ (c = -((k + 1 : Nat) : Int) ∧ d = -1) := by
  by_cases posOne : d = 1
  · subst d
    rw [Int.tdiv_one]
    exact ⟨fun _ pair => absurd pair.2 (by decide), fun _ => hc⟩
  by_cases negOne : d = -1
  · subst d
    rw [Int.tdiv_neg, Int.tdiv_one]
    constructor
    · intro h pair
      exact ((neg_in_bounds_iff hc).mp h) pair.1
    · intro h
      exact (neg_in_bounds_iff hc).mpr (fun heq => h ⟨heq, rfl⟩)
  have denom : 1 < d.natAbs := natAbs_gt_one nz posOne negOne
  have num : c.natAbs ≤ k + 1 := natAbs_le_of_bounds hc
  have quot : (c.tdiv d).natAbs < k + 1 := by
    rw [Int.natAbs_tdiv]
    by_cases zero : c.natAbs = 0
    · rw [zero]
      change 0 / d.natAbs < k + 1
      rw [Nat.zero_div]
      exact Nat.succ_pos k
    exact Nat.lt_of_lt_of_le (Nat.div_lt_self (Nat.pos_of_ne_zero zero) denom) num
  exact ⟨fun _ pair => negOne pair.2, fun _ => bounds_of_natAbs_lt quot⟩

/-- The signed-64 division overflow test used by the C prototype. -/
theorem price_division_guard {c d : Int} (hc : minI ≤ c ∧ c ≤ maxI) (nz : d ≠ 0) :
    (minI ≤ c.tdiv d ∧ c.tdiv d ≤ maxI) ↔ ¬ (c = minI ∧ d = -1) :=
  division_guard_aux 9223372036854775807 hc nz

/-- A single failure exit for checked multiply, division and addition. All
    operations here are mathematical integers. The lowering can pass its
    intermediates directly and use the caller's zero fallback on any fault. -/
def priceBranch (a b c d : Int) : Int :=
  let product := a * b
  if minI ≤ product ∧ product ≤ maxI then
    if d = 0 then 0 else
    if c = minI ∧ d = -1 then 0 else
    let total := product + Int.tdiv c d
    if minI ≤ total ∧ total ≤ maxI then total else 0
  else 0

/-- The benchmark expression and the fused failure exit give the same value.
    The separate quotient check preserves a division fault even when adding
    the product would bring the mathematical sum back into range. -/
theorem price_branch_equivalent (ρ : Nat → Val) (a b c d : Int)
    (numerator : minI ≤ c ∧ c ≤ maxI) :
    eval ρ (.elvis (.try_ (.bin .add (.bin .mul (.lit a) (.lit b))
                                    (.bin .div (.lit c) (.lit d)))) (.lit 0)) =
      .val (.int (priceBranch a b c d)) := by
  by_cases product : minI ≤ a * b ∧ a * b ≤ maxI
  · by_cases zero : d = 0
    · simp only [priceBranch, eval, binVal, checked, if_pos product, if_pos zero]
    · by_cases overflow : c = minI ∧ d = -1
      · have quotient := fun fits => (price_division_guard numerator zero).mp fits overflow
        simp only [priceBranch, eval, binVal, checked, if_pos product, if_neg zero,
          if_pos overflow, if_neg quotient]
      · have quotient := (price_division_guard numerator zero).mpr overflow
        by_cases total : minI ≤ a * b + Int.tdiv c d ∧ a * b + Int.tdiv c d ≤ maxI
        · simp only [priceBranch, eval, binVal, checked, if_pos product, if_neg zero,
            if_neg overflow, if_pos quotient, if_pos total]
        · simp only [priceBranch, eval, binVal, checked, if_pos product, if_neg zero,
            if_neg overflow, if_pos quotient, if_neg total]
  · simp only [priceBranch, eval, binVal, checked, if_neg product]

example : priceBranch maxI 2 1 0 = 0 := by decide
example : priceBranch (-1) 1 minI (-1) = 0 := by decide
example : priceBranch maxI 1 1 1 = 0 := by decide
example : priceBranch 5 4 (-5) 2 = 18 := by decide
example : priceBranch 0 0 minI 1 = minI := by decide
example : priceBranch 0 0 minI (-2) = 4611686018427387904 := by decide

/-- Both placements agree on pure arithmetic: the dispute is only about comparisons. -/
theorem A_B_agree_on_arithmetic : parse placementA tArith = parse placementB tArith := by decide

/-- Placement A reads `try a / b > limit ?: false` as `(try (a / b > limit)) ?: false`. -/
theorem A_limit_parse :
    parse placementA tLimit = some
      (.elvis (.try_ (.bin .gt (.bin .div (.v 0) (.v 1)) (.v 2))) (.bool false)) := by
  decide

theorem A_limit_accepted : checks placementA tLimit = some (.bool, false) := by decide
theorem A_divisible_accepted : checks placementA tDivisible = some (.bool, false) := by decide
theorem A_two_tests_accepted : checks placementA tTwoTests = some (.bool, false) := by decide

/-- Placement B reads the same text as `((try a / b) > limit) ?: false`, and
    the checker rejects it: a `Result` is compared with an `int`. -/
theorem B_limit_parse :
    parse placementB tLimit = some
      (.elvis (.bin .gt (.try_ (.bin .div (.v 0) (.v 1))) (.v 2)) (.bool false)) := by
  decide

theorem B_limit_rejected : checks placementB tLimit = none := by decide
theorem B_divisible_rejected : checks placementB tDivisible = none := by decide
theorem B_two_tests_rejected : checks placementB tTwoTests = none := by decide

/-- Under B the numeric test needs parentheses to compile. -/
theorem B_limit_needs_parens : checks placementB tLimitParens = some (.bool, false) := by decide

/-- Placement A's cost: `try a + b == r` puts the comparison inside the `try`
    and the checker rejects it (an `int` compared with a `Result`). -/
theorem A_compare_result_rejected : checks placementA tCompareResult = none := by decide

/-- Placement B accepts that one program. -/
theorem B_compare_result_accepted : checks placementB tCompareResult = some (.bool, false) := by decide

/-- Under A the parenthesised form compiles, as rule 2 says. -/
theorem A_compare_result_parens_accepted :
    checks placementA tCompareResultParens = some (.bool, false) := by decide

/-- In neither placement does the disputed text run with the wrong meaning:
    whichever reading is not the intended one is a compile error. -/
theorem precedence_dispute_never_runs_wrong :
    checks placementB tLimit = none ∧ checks placementB tDivisible = none ∧
    checks placementB tTwoTests = none ∧ checks placementA tCompareResult = none := by decide

/-- `try` as an operand needs parentheses, in both placements. -/
theorem operand_needs_parens :
    parse placementA tOperandBare = none ∧ parse placementB tOperandBare = none ∧
    checks placementA tOperandParens = some (.int, true) := by decide

/-- The divisibility test under placement A is total: for every pair of
    integers it returns a `bool`, including `d = 0` and `MIN % -1`. -/
theorem A_divisible_total (ρ : Nat → Val) (hρ : ∀ i, HasTy (ρ i) (Γ0 i)) :
    ∃ e, parse placementA tDivisible = some e ∧ ∃ b, eval ρ e = .val (.bool b) := by
  refine ⟨.elvis (.try_ (.bin .eq (.bin .rem (.v 0) (.v 1)) (.lit 0))) (.bool false), by decide, ?_⟩
  obtain ⟨v, ev, hv⟩ := accepted_program_returns_a_value Γ0 ρ hρ
    (.elvis (.try_ (.bin .eq (.bin .rem (.v 0) (.v 1)) (.lit 0))) (.bool false)) .bool (by decide)
  cases hv with
  | bool b => exact ⟨b, ev⟩

/-! ## Rule 7: wildcard-free sum matching vs catch-all matching

  A closed sum type (such as `E` in `Result<T, E>`) is a list of cases. An arm
  names a case (`some c`) or is a catch-all (`none`). `strict` names every case
  with no catch-all; `lax` also permits a catch-all. -/

def strict (cases : List Nat) (arms : List (Option Nat)) : Prop :=
  (∀ a ∈ arms, ∃ c, a = some c ∧ c ∈ cases) ∧ (∀ c ∈ cases, some c ∈ arms)

def lax (cases : List Nat) (arms : List (Option Nat)) : Prop :=
  none ∈ arms ∨ ∀ c ∈ cases, some c ∈ arms

/-- The arm that runs for case `c`: the first one that names it or catches all. -/
def selected (arms : List (Option Nat)) (c : Nat) : Option (Option Nat) :=
  arms.find? (fun a => a = some c ∨ a = none)

/-- Adding a case to a closed sum breaks every wildcard-free match over it. -/
theorem new_case_breaks_every_strict_match (cases : List Nat) (arms : List (Option Nat))
    (c : Nat) (hnew : c ∉ cases) (h : strict cases arms) : ¬ strict (c :: cases) arms := by
  intro h'
  have hc : some c ∈ arms := h'.2 c (List.mem_cons_self ..)
  obtain ⟨c', hc', hmem⟩ := h.1 (some c) hc
  cases hc'
  exact hnew hmem

/-- Under the usual check, a match with a catch-all still compiles after a case is added. -/
theorem catch_all_survives_new_case (cases : List Nat) (arms : List (Option Nat)) (c : Nat)
    (hall : none ∈ arms) : lax (c :: cases) arms :=
  Or.inl hall

/-- And the new case is then handled by the catch-all: code written before the
    case existed decides what the new failure means. -/
theorem catch_all_takes_the_new_case (arms : List (Option Nat)) (c : Nat)
    (hall : none ∈ arms) (hnot : some c ∉ arms) : selected arms c = some none := by
  induction arms with
  | nil => cases hall
  | cons a rest ih =>
    simp only [selected, List.find?_cons]
    cases a with
    | none => simp
    | some c' =>
      have hne : c' ≠ c := by
        intro heq; subst heq; exact hnot (List.mem_cons_self ..)
      have hall' : none ∈ rest := by
        cases hall with
        | tail _ h => exact h
      have hnot' : some c ∉ rest := fun h => hnot (List.mem_cons_of_mem _ h)
      simpa [hne, selected] using ih hall' hnot'

/-- Under a wildcard-free match every case runs the arm that names it. -/
theorem strict_match_runs_the_named_arm (cases : List Nat) (arms : List (Option Nat))
    (c : Nat) (hc : c ∈ cases) (h : strict cases arms) : selected arms c = some (some c) := by
  have hmem : some c ∈ arms := h.2 c hc
  have hno : none ∉ arms := by
    intro hn
    obtain ⟨_, hx, _⟩ := h.1 none hn
    cases hx
  clear h hc
  induction arms with
  | nil => cases hmem
  | cons a rest ih =>
    simp only [selected, List.find?_cons]
    cases a with
    | none => exact absurd (List.mem_cons_self ..) hno
    | some c' =>
      by_cases heq : c' = c
      · subst heq; simp
      · have hmem' : some c ∈ rest := by
          cases hmem with
          | head => exact absurd rfl heq
          | tail _ h => exact h
        have hno' : none ∉ rest := fun h => hno (List.mem_cons_of_mem _ h)
        simpa [heq, selected] using ih hmem' hno'

/-- Wildcard-free matching is strictly stronger than lax matching. -/
theorem strict_implies_lax (cases : List Nat) (arms : List (Option Nat))
    (h : strict cases arms) : lax cases arms :=
  Or.inr h.2

end TrySurface

open TrySurface in
#print axioms sound
open TrySurface in
#print axioms accepted_program_returns_a_value
open TrySurface in
#print axioms bare_arithmetic_is_rejected
open TrySurface in
#print axioms A_divisible_total
open TrySurface in
#print axioms precedence_dispute_never_runs_wrong
open TrySurface in
#print axioms operand_needs_parens
open TrySurface in
#print axioms try_never_faults
open TrySurface in
#print axioms price_branch_equivalent
open TrySurface in
#print axioms price_division_guard
open TrySurface in
#print axioms try_elvis_literal_never_faults
open TrySurface in
#print axioms min_div_neg_one_is_overflow
open TrySurface in
#print axioms min_rem_neg_one_is_zero
open TrySurface in
#print axioms new_case_breaks_every_strict_match
open TrySurface in
#print axioms catch_all_takes_the_new_case
open TrySurface in
#print axioms strict_match_runs_the_named_arm
