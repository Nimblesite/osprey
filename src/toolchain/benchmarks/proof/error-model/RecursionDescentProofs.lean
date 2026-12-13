/- [ERR-DEADLINE] Osprey-kernel proofs that recursion is `div` unless it descends
   (structural descent signed 3/3 as [ERR-DEADLINE-RECURSION]; the bounded-integer theorems
   below back a proposal that is not yet signed). Every theorem is `axioms: none`,
   replayed on `check-batch.{gc,arc,wasm}` via `verify_osprey_kernel.sh`, using only `rfl`,
   `cases`, `injection` and structural induction. Moved out of `GapResolutionProofs.lean` unchanged.
-/

namespace RecursionDescent

/-! ## Recursion termination — [ERR-DEADLINE] structural descent

   A recursive function is total when every self-call passes a strict part of
   its parameter that a `match` took apart (Abel and Altenkirch, JFP 2002;
   Koka's `div` inference, Leijen, MSFP 2014). `Tree` stands for any finite
   data a `match` destructures (a list's `[_, ...rest]` is `node _ rest`). The
   node arm may call itself on the left or right part, or on the whole
   parameter; `descends` is the check. `run` evaluates with fuel, `none` meaning
   the fuel ran out. -/

inductive Tree where
  | leaf : Tree
  | node : Tree → Tree → Tree

def size : Tree → Nat
  | .leaf => 0
  | .node l r => size l + size r + 1

inductive Arm where
  | lit : Nat → Arm
  | onLeft : Arm
  | onRight : Arm
  | onWhole : Arm
  | plus : Arm → Arm → Arm

def descends : Arm → Bool
  | .onWhole => false
  | .plus a b => descends a && descends b
  | _ => true

def both : Option Nat → Option Nat → Option Nat
  | some x, some y => some (x + y)
  | _, _ => none

def arm (call : Tree → Option Nat) (l r whole : Tree) : Arm → Option Nat
  | .lit n => some n
  | .onLeft => call l
  | .onRight => call r
  | .onWhole => call whole
  | .plus a b => both (arm call l r whole a) (arm call l r whole b)

def run (z : Nat) (body : Arm) : Nat → Tree → Option Nat
  | 0, _ => none
  | _ + 1, .leaf => some z
  | k + 1, .node l r => arm (run z body k) l r (.node l r) body

def Done (o : Option Nat) : Prop := ∃ n, o = some n

theorem descending_arm_finishes (call : Tree → Option Nat) (l r w : Tree)
    (hl : Done (call l)) (hr : Done (call r)) :
    ∀ b, descends b = true → Done (arm call l r w b)
  | .lit n, _ => ⟨n, rfl⟩
  | .onLeft, _ => hl
  | .onRight, _ => hr
  | .onWhole, h => Bool.noConfusion h
  | .plus a b, h => by
    cases ha : descends a with
    | false =>
      have h' : (descends a && descends b) = true := h
      rw [ha] at h'
      exact Bool.noConfusion h'
    | true =>
      have h' : (descends a && descends b) = true := h
      rw [ha] at h'
      have ⟨x, hx⟩ := descending_arm_finishes call l r w hl hr a ha
      have ⟨y, hy⟩ := descending_arm_finishes call l r w hl hr b h'
      exact ⟨x + y, by show both (arm call l r w a) (arm call l r w b) = some (x + y); rw [hx, hy]; rfl⟩

theorem descending_recursion_terminates (z : Nat) (b : Arm) (hb : descends b = true) :
    ∀ t k, size t < k → Done (run z b k t)
  | .leaf, 0, h => absurd h (Nat.not_lt_zero _)
  | .leaf, _ + 1, _ => ⟨z, rfl⟩
  | .node _ _, 0, h => absurd h (Nat.not_lt_zero _)
  | .node l r, k + 1, h =>
    have hm : size l + size r < k := Nat.lt_of_succ_lt_succ h
    descending_arm_finishes (run z b k) l r (.node l r)
      (descending_recursion_terminates z b hb l k (Nat.lt_of_le_of_lt (Nat.le_add_right _ _) hm))
      (descending_recursion_terminates z b hb r k (Nat.lt_of_le_of_lt (Nat.le_add_left _ _) hm))
      b hb

theorem whole_parameter_call_is_rejected : descends .onWhole = false := rfl

theorem tail_descent_is_accepted : descends (.plus (.lit 1) .onRight) = true := rfl

theorem whole_parameter_call_never_returns (z : Nat) (l r : Tree) :
    ∀ k, run z .onWhole k (.node l r) = none
  | 0 => rfl
  | k + 1 => whole_parameter_call_never_returns z l r k

/-! ### Fixed decreasing parameter

   `calls a b` lists the argument pairs a two-parameter body calls itself
   with. When the first parameter shrinks on every call the recursion ends;
   letting each call pick its own shrinking parameter does not: `ping` shrinks
   `a` on one call and `b` on the next, and loops. -/

def sumAll (z : Nat) : List (Option Nat) → Option Nat
  | [] => some z
  | o :: rest => both o (sumAll z rest)

def runPair (z : Nat) (calls : Tree → Tree → List (Tree × Tree)) :
    Nat → Tree → Tree → Option Nat
  | 0, _, _ => none
  | k + 1, a, b => sumAll z ((calls a b).map (fun c => runPair z calls k c.1 c.2))

theorem every_result_done (z : Nat) (f : Tree × Tree → Option Nat) :
    ∀ l : List (Tree × Tree), (∀ c, List.Mem c l → Done (f c)) → Done (sumAll z (l.map f))
  | [], _ => ⟨z, rfl⟩
  | c :: rest, h =>
    have ⟨x, hx⟩ := h c (List.Mem.head rest)
    have ⟨y, hy⟩ := every_result_done z f rest (fun d hd => h d (List.Mem.tail c hd))
    ⟨x + y, by show both (f c) (sumAll z (rest.map f)) = some (x + y); rw [hx, hy]; rfl⟩

theorem fixed_parameter_descent_terminates (z : Nat) (calls : Tree → Tree → List (Tree × Tree))
    (shrinks : ∀ a b c, List.Mem c (calls a b) → size c.1 < size a) :
    ∀ k a b, size a < k → Done (runPair z calls k a b)
  | 0, _, _, h => absurd h (Nat.not_lt_zero _)
  | k + 1, a, b, h =>
    every_result_done z (fun c => runPair z calls k c.1 c.2) (calls a b) (fun c hc =>
      fixed_parameter_descent_terminates z calls shrinks k c.1 c.2
        (Nat.lt_of_lt_of_le (shrinks a b c hc) (Nat.le_of_lt_succ h)))

def ping : Tree → Tree → List (Tree × Tree)
  | .node al _, b => [(al, .node b b)]
  | .leaf, .node bl _ => [(.node .leaf .leaf, bl)]
  | .leaf, .leaf => []

def pair1 : Tree := .node .leaf .leaf

theorem ping_first_call_shrinks_a : size (.leaf : Tree) < size pair1 := Nat.lt_succ_self 0

theorem ping_second_call_shrinks_b : size pair1 < size (.node pair1 pair1 : Tree) :=
  Nat.lt_succ_of_le (Nat.le_add_left 1 1)

theorem per_call_parameter_choice_loops (z : Nat) :
    ∀ k, runPair z ping k pair1 pair1 = none ∧ runPair z ping k .leaf (.node pair1 pair1) = none
  | 0 => ⟨rfl, rfl⟩
  | k + 1 =>
    have ih := per_call_parameter_choice_loops z k
    ⟨by show both (runPair z ping k .leaf (.node pair1 pair1)) (some z) = none; rw [ih.2]; rfl,
     by show both (runPair z ping k pair1 pair1) (some z) = none; rw [ih.1]; rfl⟩

/-! ### Bounded integer descent

   A row walk `rowDot(…, c + 1)` terminates when the same parameter advances
   by one only under a dominating strict comparison against a bound passed
   unchanged. The distance `b - p` shrinks on every call, and `p < b ≤ max`
   keeps `p + 1` inside the signed width. An equality-only guard does not
   bound a walk that starts past `b`, and a bound that moves with `p` never
   closes the gap. -/

def ascend (b z : Nat) : Nat → Nat → Option Nat
  | 0, _ => none
  | k + 1, p => match Nat.blt p b with
    | true => ascend b z k (p + 1)
    | false => some z

theorem strict_bounded_ascent_terminates (b z : Nat) :
    ∀ k p d, b = p + d → d < k → Done (ascend b z k p)
  | 0, _, _, _, h => absurd h (Nat.not_lt_zero _)
  | k + 1, p, d, hb, h => by
    show Done (match Nat.blt p b with | true => ascend b z k (p + 1) | false => some z)
    cases hl : Nat.blt p b with
    | false => exact ⟨z, rfl⟩
    | true =>
      cases d with
      | zero =>
        have hle : p + 1 ≤ b := Nat.le_of_ble_eq_true hl
        rw [hb] at hle
        exact absurd hle (Nat.not_succ_le_self p)
      | succ d =>
        exact strict_bounded_ascent_terminates b z k (p + 1) d
          (hb.trans (Nat.succ_add p d).symm) (Nat.lt_of_succ_lt_succ h)

def descend (b z : Nat) : Nat → Nat → Option Nat
  | 0, _ => none
  | k + 1, p => match p with
    | 0 => some z
    | q + 1 => match Nat.blt b (q + 1) with
      | true => descend b z k q
      | false => some z

theorem strict_bounded_descent_terminates (b z : Nat) :
    ∀ k p, p < k → Done (descend b z k p)
  | 0, _, h => absurd h (Nat.not_lt_zero _)
  | _ + 1, 0, _ => ⟨z, rfl⟩
  | k + 1, q + 1, h => by
    show Done (match Nat.blt b (q + 1) with | true => descend b z k q | false => some z)
    cases Nat.blt b (q + 1) with
    | false => exact ⟨z, rfl⟩
    | true => exact strict_bounded_descent_terminates b z k q (Nat.lt_of_succ_lt_succ h)

theorem strict_step_fits_width (p b max : Nat) (hp : p < b) (hb : b ≤ max) : p + 1 ≤ max :=
  Nat.le_trans hp hb

/-- A signed `w`-bit integer in two's complement, held biased by `2^(w-1)`:
    `biased = value + 2^(w-1)`, so the minimum is `0`, order is `Nat` order and
    `+ 1` is `Nat` successor. Negative values and the minimum are covered. -/
structure Signed (w : Nat) where
  biased : Nat

def Signed.lt {w : Nat} (a b : Signed w) : Bool := Nat.blt a.biased b.biased

def Signed.succ {w : Nat} (a : Signed w) : Signed w := ⟨a.biased + 1⟩

def ascendSigned {w : Nat} (b : Signed w) (z : Nat) : Nat → Signed w → Option Nat
  | 0, _ => none
  | k + 1, p => match p.lt b with
    | true => ascendSigned b z k p.succ
    | false => some z

theorem signed_bounded_ascent_terminates {w : Nat} (b : Signed w) (z : Nat) :
    ∀ k (p : Signed w) d, b.biased = p.biased + d → d < k → Done (ascendSigned b z k p)
  | 0, _, _, _, h => absurd h (Nat.not_lt_zero _)
  | k + 1, p, d, hb, h => by
    show Done (match Nat.blt p.biased b.biased with
      | true => ascendSigned b z k p.succ | false => some z)
    cases hl : Nat.blt p.biased b.biased with
    | false => exact ⟨z, rfl⟩
    | true =>
      cases d with
      | zero =>
        have hle : p.biased + 1 ≤ b.biased := Nat.le_of_ble_eq_true hl
        rw [hb] at hle
        exact absurd hle (Nat.not_succ_le_self p.biased)
      | succ d =>
        exact signed_bounded_ascent_terminates b z k p.succ d
          (hb.trans (Nat.succ_add p.biased d).symm) (Nat.lt_of_succ_lt_succ h)

def Signed.pred {w : Nat} (a : Signed w) : Signed w := ⟨a.biased - 1⟩

def descendSigned {w : Nat} (b : Signed w) (z : Nat) : Nat → Signed w → Option Nat
  | 0, _ => none
  | k + 1, p => match b.lt p with
    | true => descendSigned b z k p.pred
    | false => some z

theorem signed_bounded_descent_terminates {w : Nat} (b : Signed w) (z : Nat) :
    ∀ k (p : Signed w), p.biased < k → Done (descendSigned b z k p)
  | 0, _, h => absurd h (Nat.not_lt_zero _)
  | k + 1, p, h => by
    show Done (match Nat.blt b.biased p.biased with
      | true => descendSigned b z k p.pred | false => some z)
    cases hl : Nat.blt b.biased p.biased with
    | false => exact ⟨z, rfl⟩
    | true =>
      cases hp : p.biased with
      | zero =>
        have hle : b.biased + 1 ≤ p.biased := Nat.le_of_ble_eq_true hl
        rw [hp] at hle
        exact absurd hle (Nat.not_succ_le_zero _)
      | succ q =>
        have hq : p.pred.biased = q := by show p.biased - 1 = q; rw [hp]; rfl
        apply signed_bounded_descent_terminates b z k p.pred
        rw [hq]
        rw [hp] at h
        exact Nat.lt_of_succ_lt_succ h

/-- `b < p` keeps `p - 1` at or above the minimum: the biased value stays a
    natural number, so the step never leaves the width from below. -/
theorem signed_descent_step_fits_width {w : Nat} (p b : Signed w)
    (hp : b.biased < p.biased) : p.pred.biased + 1 = p.biased :=
  Nat.succ_pred_eq_of_pos (Nat.lt_of_le_of_lt (Nat.zero_le _) hp)

/-- `p < b` and `b ≤ max` keep `p + 1` within the width, from the minimum up. -/
theorem signed_step_fits_width {w : Nat} (p b : Signed w) (hp : p.biased < b.biased)
    (hb : b.biased ≤ 2 ^ w - 1) : p.succ.biased ≤ 2 ^ w - 1 :=
  Nat.le_trans hp hb

/-- Floats are excluded: past `2^53`, `x + 1.0` rounds back to `x`, so a
    walk under `x < 1e20` stops moving. `roundedWalk` takes that rounded step. -/
def roundedWalk (b z : Nat) : Nat → Nat → Option Nat
  | 0, _ => none
  | k + 1, x => match Nat.blt x b with
    | true => roundedWalk b z k x
    | false => some z

theorem rounded_float_step_never_returns (b z x : Nat) (hx : x < b) :
    ∀ k, roundedWalk b z k x = none
  | 0 => rfl
  | k + 1 => by
    show (match Nat.blt x b with | true => roundedWalk b z k x | false => some z) = none
    have hl : Nat.blt x b = true := Nat.ble_eq_true_of_le hx
    rw [hl]
    exact rounded_float_step_never_returns b z x hx k

def equalityWalk (b z : Nat) : Nat → Nat → Option Nat
  | 0, _ => none
  | k + 1, p => match Nat.beq p b with
    | true => some z
    | false => equalityWalk b z k (p + 1)

theorem equality_guard_past_bound_never_returns (b z : Nat) :
    ∀ k d, equalityWalk b z k (b + d + 1) = none
  | 0, _ => rfl
  | k + 1, d => by
    show (match Nat.beq (b + d + 1) b with
      | true => some z | false => equalityWalk b z k (b + d + 1 + 1)) = none
    cases hq : Nat.beq (b + d + 1) b with
    | true =>
      have e : b + d + 1 = b := Nat.eq_of_beq_eq_true hq
      have hle : b + d + 1 ≤ b + d := Nat.le_trans (Nat.le_of_eq e) (Nat.le_add_right b d)
      exact absurd hle (Nat.not_succ_le_self (b + d))
    | false => exact equality_guard_past_bound_never_returns b z k (d + 1)

def movingBound (z : Nat) : Nat → Nat → Nat → Option Nat
  | 0, _, _ => none
  | k + 1, p, b => match Nat.blt p b with
    | true => movingBound z k (p + 1) (b + 1)
    | false => some z

theorem moving_bound_never_closes (z : Nat) :
    ∀ k p d, movingBound z k p (p + d + 1) = none
  | 0, _, _ => rfl
  | k + 1, p, d => by
    show (match Nat.blt p (p + d + 1) with
      | true => movingBound z k (p + 1) (p + d + 1 + 1) | false => some z) = none
    have hlt : Nat.blt p (p + d + 1) = true :=
      Nat.ble_eq_true_of_le (Nat.succ_le_succ (Nat.le_add_right p d))
    rw [hlt]
    have e : p + d + 1 + 1 = (p + 1) + d + 1 := by rw [Nat.succ_add p d]
    rw [e]
    exact moving_bound_never_closes z k (p + 1) d

end RecursionDescent
