/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
import bounded_rules
import Int64Facts

/-!
  What the termination checker's bounded integer descent rules guarantee, for every
  Osprey integer width (`int8`/`uint8`, `int16`/`uint16`, `int32`/`uint32`, `int64`/`uint64`),
  every arithmetic mode (checked `+`/`-`, wrapping `wrapAdd`/`wrapSub`, saturating
  `satAdd`/`satSub`), and every starting value and bound ([CORRECT-BY-CONSTRUCTION],
  [MATH-CODE-RUST], [ERR-DEADLINE-RECURSION-BOUNDED]).

  This file imports `src/toolchain/crates/osprey-types/src/effect_rows/bounded_rules.lean`,
  the very file that `osprey-types`'s `build.rs` compiles into Rust for `effect_rows/bounded.rs`,
  so a wrong decision there fails here. `make _test_bounded_rules_proofs` checks it on every CI run.

  Stated (with zero assumptions):
  - `guard_relation_exact`: `guardRelation op holds` answers `1` exactly when `op` evaluating to
    `holds` is logically equivalent to strict `<` over all integers (never accepting `<=`, `>=`,
    `==`, `!=` or any unknown comparison), `2` exactly when it is equivalent to strict `>`, and
    `0` otherwise.
  - `step_reaches_bound`: `stepAllowed up adds commuted delta` is true if and only if `delta > 0`
    and the step shrinks distance on the strict side without overflowing. Whenever it holds:
    for every Osprey integer width (signed or unsigned), every arithmetic mode (checked, wrapping,
    saturating), and every pair `(p, b)` in that width on the strict side of `b`, the step never
    overflows, never wraps around, never stalls at an endpoint, agrees with `p ± 1`, strictly
    shrinks `|b - p|`, and any byte-sized walk reaches the bound within `|b - p|` steps.

  Not proved here:
  - AST extraction of comparison and step expressions in `bounded.rs` and recursion-graph
    traversal in `termination.rs` (`evidence.txt` tests `bounded-steps` with break patches);
  - the generator that writes the Rust (`make _test_rust_agrees_with_lean` compares it with Lean).
  Trusted: Lean and the Rust compiler.
-/

namespace types.BoundedRulesProofs

open types.BoundedRules
open Int64Facts

/-- The four integer widths of Osprey (`int8`/`uint8`, `int16`/`uint16`, `int32`/`uint32`, `int64`/`uint64`). -/
inductive Width where
  | w8
  | w16
  | w32
  | w64
  deriving DecidableEq

/-- The three integer arithmetic families accepted by bounded recursion (`+`/`-`, `wrapAdd`/`wrapSub`, `satAdd`/`satSub`). -/
inductive ArithMode where
  | checked
  | wrapping
  | saturating
  deriving DecidableEq

/-- Number of bits of a width. -/
def Width.bits : Width → Nat
  | .w8 => 8
  | .w16 => 16
  | .w32 => 32
  | .w64 => 64

/-- Least value of a `bits`-bit signed or unsigned integer. -/
def lowBound (bits : Nat) (signed : Bool) : Int :=
  if signed then -(2 ^ (bits - 1) : Int) else 0

/-- Greatest value of a `bits`-bit signed or unsigned integer. -/
def highBound (bits : Nat) (signed : Bool) : Int :=
  if signed then (2 ^ (bits - 1) : Int) - 1 else (2 ^ bits : Int) - 1

/-- Whether whole number `x` fits inside a `bits`-bit signed or unsigned integer. -/
def InWidth (bits : Nat) (signed : Bool) (x : Int) : Prop :=
  lowBound bits signed ≤ x ∧ x ≤ highBound bits signed

instance (bits : Nat) (signed : Bool) (x : Int) : Decidable (InWidth bits signed x) :=
  inferInstanceAs (Decidable (_ ∧ _))

/-- Wrapping a whole number into a `bits`-bit signed or unsigned integer. -/
def wrapWidth (bits : Nat) (signed : Bool) (n : Int) : Int :=
  let m : Int := 2 ^ bits
  let r := n % m
  if signed && decide ((2 ^ (bits - 1) : Int) ≤ r) then r - m else r

/-- Clamping a whole number to the ends of a `bits`-bit signed or unsigned integer. -/
def satWidth (bits : Nat) (signed : Bool) (n : Int) : Int :=
  max (lowBound bits signed) (min n (highBound bits signed))

/-- Truth of comparison `op` on whole numbers `a` and `b` (`other` stands for any non-order operator). -/
def cmpTruth (op : Int64) (a b : Int) (other : Bool) : Bool :=
  if op == 1 then decide (a < b)
  else if op == 2 then decide (a ≤ b)
  else if op == 3 then decide (b < a)
  else if op == 4 then decide (b ≤ a)
  else other

/-- Whether `cmpTruth op _ _ _` agrees with strict `<` on `(0, 1)`, `(0, 0)`, `(1, 0)` for both `other` values. -/
def agreesStrictLess (op : Int64) (holds : Bool) : Bool :=
  cmpTruth op 0 1 false == holds && cmpTruth op 0 1 true == holds &&
  cmpTruth op 0 0 false != holds && cmpTruth op 0 0 true != holds &&
  cmpTruth op 1 0 false != holds && cmpTruth op 1 0 true != holds

/-- Whether `cmpTruth op _ _ _` agrees with strict `>` on `(1, 0)`, `(0, 0)`, `(0, 1)` for both `other` values. -/
def agreesStrictGreater (op : Int64) (holds : Bool) : Bool :=
  cmpTruth op 1 0 false == holds && cmpTruth op 1 0 true == holds &&
  cmpTruth op 0 0 false != holds && cmpTruth op 0 0 true != holds &&
  cmpTruth op 0 1 false != holds && cmpTruth op 0 1 true != holds

/-- Result of executing an additive (`adds = true`) or subtractive (`adds = false`) step in `mode`
    on operand `p` and constant `delta` (`commuted = true` for `delta op p`, `false` for `p op delta`)
    at width `bits`. Checked operations return `none` on overflow; wrapping wraps; saturating clamps. -/
def evalStep (bits : Nat) (signed : Bool) (mode : ArithMode) (adds commuted : Bool) (p delta : Int) : Option Int :=
  let lhs := if commuted then delta else p
  let rhs := if commuted then p else delta
  let raw := if adds then lhs + rhs else lhs - rhs
  match mode with
  | .checked => if InWidth bits signed raw then some raw else none
  | .wrapping => some (wrapWidth bits signed raw)
  | .saturating => some (satWidth bits signed raw)

/-- Whether one step in `mode` from `p` toward `b` succeeds inside `bits` and strictly decreases `|b - p|`. -/
def shrinksAt (bits : Nat) (signed : Bool) (mode : ArithMode) (adds commuted : Bool) (delta p b : Int) : Bool :=
  match evalStep bits signed mode adds commuted p delta with
  | none => false
  | some next => decide (InWidth bits signed next) && decide ((b - next).natAbs < (b - p).natAbs)

/-- Whether all three arithmetic modes (`checked`, `wrapping`, `saturating`) succeed, stay in width,
    and equal `expected` while strictly decreasing `|b - p|`. -/
def allModesStep (bits : Nat) (signed adds commuted : Bool) (delta p b expected : Int) : Bool :=
  shrinksAt bits signed .checked adds commuted delta p b &&
  shrinksAt bits signed .wrapping adds commuted delta p b &&
  shrinksAt bits signed .saturating adds commuted delta p b &&
  (evalStep bits signed .checked adds commuted p delta == some expected) &&
  (evalStep bits signed .wrapping adds commuted p delta == some expected) &&
  (evalStep bits signed .saturating adds commuted p delta == some expected)

/-- Running a bounded walk in `mode` from `p` toward `b` for at most `fuel` steps while `inGuard` holds. -/
def walkEnds (bits : Nat) (signed : Bool) (mode : ArithMode) (inGuard : Int → Bool)
    (adds commuted : Bool) (delta : Int) : Nat → Int → Bool
  | 0, p => !inGuard p
  | fuel + 1, p =>
    if !inGuard p then true
    else match evalStep bits signed mode adds commuted p delta with
      | none => false
      | some next => walkEnds bits signed mode inGuard adds commuted delta fuel next

private theorem pow_split {bits : Nat} (hb : 1 ≤ bits) :
    (0 : Int) < 2 ^ (bits - 1) ∧ (2 ^ bits : Int) = 2 * (2 ^ (bits - 1) : Int) := by
  refine ⟨Int.pow_pos (by decide), ?_⟩
  have h : bits = (bits - 1) + 1 := by omega
  conv => lhs; rw [h]
  rw [Int.pow_succ]
  omega

private theorem wrapWidth_inWidth {bits : Nat} (hb : 1 ≤ bits) (signed : Bool) (n : Int) :
    InWidth bits signed (wrapWidth bits signed n) := by
  have ⟨hh, hsp⟩ := pow_split hb
  have hlo : 0 ≤ n % (2 ^ bits : Int) := Int.emod_nonneg n (by omega)
  have hhi : n % (2 ^ bits : Int) < (2 ^ bits : Int) := Int.emod_lt_of_pos n (by omega)
  unfold wrapWidth InWidth lowBound highBound
  cases signed with
  | false =>
    simp only [Bool.false_and, Bool.false_eq_true, ↓reduceIte]
    omega
  | true =>
    simp only [Bool.true_and, ↓reduceIte]
    by_cases ge : (2 ^ (bits - 1) : Int) ≤ n % (2 ^ bits : Int)
    · simp only [decide_eq_true ge, ↓reduceIte]; omega
    · simp only [decide_eq_false ge, Bool.false_eq_true, ↓reduceIte]; omega

private theorem wrapWidth_eq_of_inWidth {bits : Nat} (hb : 1 ≤ bits) (signed : Bool) {x : Int}
    (hx : InWidth bits signed x) : wrapWidth bits signed x = x := by
  have ⟨hh, hsp⟩ := pow_split hb
  unfold InWidth lowBound highBound at hx
  unfold wrapWidth
  cases signed with
  | false =>
    simp only [Bool.false_and, Bool.false_eq_true, ↓reduceIte] at hx ⊢
    exact Int.emod_eq_of_lt hx.1 (by omega)
  | true =>
    simp only [Bool.true_and, ↓reduceIte] at hx ⊢
    by_cases nonneg : 0 ≤ x
    · have hmod : x % (2 ^ bits : Int) = x := Int.emod_eq_of_lt nonneg (by omega)
      rw [hmod]
      have hlt : ¬ ((2 ^ (bits - 1) : Int) ≤ x) := by omega
      simp [hlt]
    · have hadd : (x + (2 ^ bits : Int)) % (2 ^ bits : Int) = x + (2 ^ bits : Int) :=
        Int.emod_eq_of_lt (by omega) (by omega)
      have hmod : x % (2 ^ bits : Int) = x + (2 ^ bits : Int) := by
        rw [← Int.add_emod_right, hadd]
      rw [hmod]
      have hge : (2 ^ (bits - 1) : Int) ≤ x + (2 ^ bits : Int) := by omega
      simp only [decide_eq_true hge, ↓reduceIte]
      omega

private theorem satWidth_eq_of_inWidth {bits : Nat} (signed : Bool) {x : Int}
    (hx : InWidth bits signed x) : satWidth bits signed x = x := by
  unfold InWidth at hx
  unfold satWidth
  omega

private theorem width_bits_ge_two (w : Width) : 2 ≤ w.bits := by
  cases w <;> decide

/-- A step whose exact answer fits is that answer in every mode. -/
private theorem evalStep_fits {bits : Nat} (hb : 1 ≤ bits) {signed : Bool} {mode : ArithMode}
    {adds commuted : Bool} {p delta next : Int}
    (exact : (if adds then (if commuted then delta else p) + (if commuted then p else delta)
      else (if commuted then delta else p) - (if commuted then p else delta)) = next)
    (hin : InWidth bits signed next) : evalStep bits signed mode adds commuted p delta = some next := by
  unfold evalStep
  dsimp only
  rw [exact]
  cases mode <;> simp [hin, wrapWidth_eq_of_inWidth hb signed hin, satWidth_eq_of_inWidth signed hin]

private theorem evalStep_unit_up {bits : Nat} (hb : 1 ≤ bits) (signed : Bool)
    (mode : ArithMode) (commuted : Bool) {p b : Int}
    (hp : InWidth bits signed p) (hbIn : InWidth bits signed b) (hlt : p < b) :
    evalStep bits signed mode true commuted p 1 = some (p + 1) ∧ InWidth bits signed (p + 1) := by
  have hnext : InWidth bits signed (p + 1) := by
    unfold InWidth at hp hbIn ⊢; omega
  have hsum : (if commuted then (1 : Int) else p) + (if commuted then p else 1) = p + 1 := by
    cases commuted <;> simp <;> omega
  exact ⟨evalStep_fits hb hsum hnext, hnext⟩

private theorem evalStep_unit_down {bits : Nat} (hb : 1 ≤ bits) (signed : Bool)
    (mode : ArithMode) {p b : Int}
    (hp : InWidth bits signed p) (hbIn : InWidth bits signed b) (hgt : b < p) :
    evalStep bits signed mode false false p 1 = some (p - 1) ∧ InWidth bits signed (p - 1) := by
  have hnext : InWidth bits signed (p - 1) := by
    unfold InWidth at hp hbIn ⊢; omega
  exact ⟨evalStep_fits hb rfl hnext, hnext⟩

/-- A walk whose every step gets nearer to `b` ends within the distance to it. -/
private theorem walk_reaches {bits : Nat} {signed : Bool} {mode : ArithMode} {adds commuted : Bool}
    {delta b : Int} {inGuard : Int → Bool}
    (nearer : ∀ p, InWidth bits signed p → inGuard p = true →
      ∃ q, evalStep bits signed mode adds commuted p delta = some q ∧ InWidth bits signed q ∧
        (b - q).natAbs < (b - p).natAbs) :
    ∀ (fuel : Nat) (p : Int), InWidth bits signed p → (b - p).natAbs ≤ fuel →
      walkEnds bits signed mode inGuard adds commuted delta fuel p = true := by
  intro fuel
  induction fuel with
  | zero =>
    intro p hp hdist
    cases hg : inGuard p with
    | false => simp [walkEnds, hg]
    | true => obtain ⟨q, _, _, hq⟩ := nearer p hp hg; omega
  | succ k ih =>
    intro p hp hdist
    cases hg : inGuard p with
    | false => simp [walkEnds, hg]
    | true =>
      obtain ⟨q, hstep, hin, hq⟩ := nearer p hp hg
      simpa [walkEnds, hg, hstep] using ih q hin (by omega)

private theorem walk_reaches_up {bits : Nat} (hb : 1 ≤ bits) (signed : Bool)
    (mode : ArithMode) (commuted : Bool) {b : Int} (hbIn : InWidth bits signed b) :
    ∀ (fuel : Nat) (p : Int), InWidth bits signed p → (b - p).natAbs ≤ fuel →
      walkEnds bits signed mode (fun x => decide (x < b)) true commuted 1 fuel p = true :=
  walk_reaches fun p hp hg =>
    have hlt : p < b := of_decide_eq_true hg
    have h := evalStep_unit_up hb signed mode commuted hp hbIn hlt
    ⟨p + 1, h.1, h.2, by omega⟩

private theorem walk_reaches_down {bits : Nat} (hb : 1 ≤ bits) (signed : Bool)
    (mode : ArithMode) {b : Int} (hbIn : InWidth bits signed b) :
    ∀ (fuel : Nat) (p : Int), InWidth bits signed p → (b - p).natAbs ≤ fuel →
      walkEnds bits signed mode (fun x => decide (b < x)) false false 1 fuel p = true :=
  walk_reaches fun p hp hg =>
    have hgt : b < p := of_decide_eq_true hg
    have h := evalStep_unit_down hb signed mode hp hbIn hgt
    ⟨p - 1, h.1, h.2, by omega⟩

private theorem in66_small {x : Int} (hlo : -(2 ^ 65 : Int) ≤ x) (hhi : x ≤ (2 ^ 65 : Int) - 1) :
    InWidth 66 true x := by
  unfold InWidth lowBound highBound
  simp only [↓reduceIte]
  exact ⟨hlo, hhi⟩

private theorem evalStep_66_exact (adds commuted : Bool) (delta : Int64) (p : Int)
    (hp : -(2 ^ 64 : Int) ≤ p ∧ p ≤ (2 ^ 64 : Int)) :
    let lhs := if commuted then delta.toInt else p
    let rhs := if commuted then p else delta.toInt
    evalStep 66 true .checked adds commuted p delta.toInt =
      some (if adds then lhs + rhs else lhs - rhs) := by
  have hd := Int64Facts.fits delta
  unfold Fits at hd
  have hraw : InWidth 66 true
      (if adds then (if commuted then delta.toInt else p) + (if commuted then p else delta.toInt)
       else (if commuted then delta.toInt else p) - (if commuted then p else delta.toInt)) := by
    cases adds <;> cases commuted <;> simp only [↓reduceIte, Bool.false_eq_true] <;> apply in66_small <;> omega
  exact evalStep_fits (by decide) rfl hraw

private theorem never {p q r s : Prop} (hp : ¬p) (hr : ¬r) : p ∧ q ↔ r ∧ s :=
  ⟨fun h => absurd h.1 hp, fun h => absurd h.1 hr⟩

/-- What an allowed step looks like: by one, and toward the bound. -/
private theorem allowed_step {up adds commuted : Bool} {delta : Int64}
    (hok : stepAllowed up adds commuted delta = true) :
    delta = 1 ∧ if up then adds = true else adds = false ∧ commuted = false := by
  unfold stepAllowed at hok
  by_cases h : delta == 1
  · refine ⟨beq_iff_eq.mp h, ?_⟩
    cases up <;> simpa [h] using hok
  · simp [h] at hok

/-- [ERR-DEADLINE-RECURSION-BOUNDED] `guardRelation op holds` answers `1` exactly when `op` evaluating
    to `holds` is logically equivalent to strict `<` over all integers, `2` exactly when it is
    logically equivalent to strict `>`, and `0` otherwise (refusing `<=`, `>=`, `==`, `!=`, and every
    unknown operator).
    If this is false: the termination checker treats a non-strict comparison such as `<=` or `>=` as
    strictly bounding a loop and accepts non-terminating recursion as total, or rejects a valid strict
    guard as potentially divergent. -/
theorem guard_relation_exact (op a b : Int64) (holds other : Bool) :
    (guardRelation op holds = 1 ↔ agreesStrictLess op holds = true) ∧
    (guardRelation op holds = 2 ↔ agreesStrictGreater op holds = true) ∧
    (guardRelation op holds = 0 ∨ guardRelation op holds = 1 ∨ guardRelation op holds = 2) ∧
    ((guardRelation op holds = 1 ∧ cmpTruth op a.toInt b.toInt other = holds) ↔
      agreesStrictLess op holds = true ∧ a.toInt < b.toInt) ∧
    ((guardRelation op holds = 2 ∧ cmpTruth op a.toInt b.toInt other = holds) ↔
      agreesStrictGreater op holds = true ∧ b.toInt < a.toInt) := by
  unfold guardRelation agreesStrictLess agreesStrictGreater cmpTruth
  cases holds
  · by_cases c4 : op == 4
    · have h4 : op = 4 := beq_iff_eq.mp c4; subst h4
      refine ⟨by decide, by decide, .inr (.inl rfl), ?_, ?_⟩
      · simp only [Bool.false_eq_true, ↓reduceIte, beq_self_eq_true, true_and, decide_eq_false_iff_not]
        have : (decide ((0 : Int) < 1) == false) = false := by decide
        have hlt : ¬ b.toInt ≤ a.toInt ↔ a.toInt < b.toInt := by omega
        simp [hlt]
      · exact never (by decide) (by decide)
    · by_cases c2 : op == 2
      · have h2 : op = 2 := beq_iff_eq.mp c2; subst h2
        refine ⟨by decide, by decide, .inr (.inr rfl), ?_, ?_⟩
        · exact never (by decide) (by decide)
        · simp only [Bool.false_eq_true, ↓reduceIte, beq_self_eq_true, true_and, decide_eq_false_iff_not]
          have hgt : ¬ a.toInt ≤ b.toInt ↔ b.toInt < a.toInt := by omega
          simp [hgt]
      · by_cases c1 : op == 1
        · obtain rfl : op = 1 := beq_iff_eq.mp c1
          exact ⟨by decide, by decide, .inl rfl, never (by decide) (by decide), never (by decide) (by decide)⟩
        by_cases c3 : op == 3
        · obtain rfl : op = 3 := beq_iff_eq.mp c3
          exact ⟨by decide, by decide, .inl rfl, never (by decide) (by decide), never (by decide) (by decide)⟩
        simp [c1, c2, c3, c4]
  · by_cases c1 : op == 1
    · have h1 : op = 1 := beq_iff_eq.mp c1; subst h1
      refine ⟨by decide, by decide, .inr (.inl rfl), ?_, ?_⟩
      · simp
      · exact never (by decide) (by decide)
    · by_cases c3 : op == 3
      · have h3 : op = 3 := beq_iff_eq.mp c3; subst h3
        refine ⟨by decide, by decide, .inr (.inr rfl), ?_, ?_⟩
        · exact never (by decide) (by decide)
        · simp
      · by_cases c2 : op == 2
        · obtain rfl : op = 2 := beq_iff_eq.mp c2
          exact ⟨by decide, by decide, .inl rfl, never (by decide) (by decide), never (by decide) (by decide)⟩
        by_cases c4 : op == 4
        · obtain rfl : op = 4 := beq_iff_eq.mp c4
          exact ⟨by decide, by decide, .inl rfl, never (by decide) (by decide), never (by decide) (by decide)⟩
        simp [c1, c2, c3, c4]

/-- [ERR-DEADLINE-RECURSION-BOUNDED] `stepAllowed up adds commuted delta` holds if and only if
    `delta > 0` and the step shrinks distance on the strict side without overflowing. Whenever it
    holds:
    - for EVERY Osprey integer width (`w8`/`w16`/`w32`/`w64`, signed or unsigned), ALL THREE
      arithmetic modes (`checked`, `wrapping`, `saturating`), and EVERY pair `(p, b)` in that width
      on the strict side of `b`, the step succeeds without overflow, stays inside the width without
      wrapping or saturating to a stall, equals `p ± 1`, and strictly shrinks `|b - p|`;
    - for EVERY byte-sized walk (`int8`/`uint8`), iterating the step in any of the three modes
      reaches the bound within `|b - p|` steps.
    If this is false: the termination checker accepts a step that overflows, wraps around, stalls, or
    moves away from the bound (making a non-terminating recursion look total), or rejects a legal unit
    step (`+`, `-`, `wrapAdd`, `satAdd`, `wrapSub`, `satSub`, or commuted addition). -/
theorem step_reaches_bound
    (up adds commuted : Bool) (delta : Int64)
    (w : Width) (signed : Bool) (pRaw bRaw : Int64) :
    let p := wrapWidth w.bits signed pRaw.toInt
    let b := wrapWidth w.bits signed bRaw.toInt
    let p8 := wrapWidth 8 signed pRaw.toInt
    let b8 := wrapWidth 8 signed bRaw.toInt
    let witnessesOk : Prop :=
      0 < delta.toInt ∧
      if up then
        shrinksAt 66 true .checked adds commuted delta.toInt 0 1 = true ∧
        shrinksAt 66 true .checked adds commuted delta.toInt 2 3 = true
      else
        shrinksAt 66 true .checked adds commuted delta.toInt 1 0 = true ∧
        shrinksAt 66 true .checked adds commuted delta.toInt (delta.toInt + 3) (delta.toInt + 2) = true
    (stepAllowed up adds commuted delta = true ↔ witnessesOk) ∧
    ((stepAllowed up adds commuted delta = true ∧ (if up then p < b else b < p)) ↔
      (witnessesOk ∧ (if up then p < b else b < p) ∧
        allModesStep w.bits signed adds commuted delta.toInt p b (if up then p + 1 else p - 1) = true)) ∧
    (stepAllowed up adds commuted delta = true ↔
      (witnessesOk ∧
        walkEnds 8 signed .checked (if up then fun x => decide (x < b8) else fun x => decide (b8 < x))
          adds commuted delta.toInt (b8 - p8).natAbs p8 = true ∧
        walkEnds 8 signed .wrapping (if up then fun x => decide (x < b8) else fun x => decide (b8 < x))
          adds commuted delta.toInt (b8 - p8).natAbs p8 = true ∧
        walkEnds 8 signed .saturating (if up then fun x => decide (x < b8) else fun x => decide (b8 < x))
          adds commuted delta.toInt (b8 - p8).natAbs p8 = true)) := by
  intro p b p8 b8 witnessesOk
  have hw : 1 ≤ w.bits := Nat.le_trans (by decide : 1 ≤ 2) (width_bits_ge_two w)
  have h8 : 1 ≤ 8 := by decide
  have hp : InWidth w.bits signed p := wrapWidth_inWidth hw signed _
  have hb : InWidth w.bits signed b := wrapWidth_inWidth hw signed _
  have hp8 : InWidth 8 signed p8 := wrapWidth_inWidth h8 signed _
  have hb8 : InWidth 8 signed b8 := wrapWidth_inWidth h8 signed _
  have hdelta := Int64Facts.fits delta
  unfold Fits at hdelta
  have h1 : (1 : Int64).toInt = 1 := by decide
  have hiff : stepAllowed up adds commuted delta = true ↔ witnessesOk := by
    constructor
    · intro hok
      obtain ⟨rfl, hdir⟩ := allowed_step hok
      cases up
      · obtain ⟨rfl, rfl⟩ := hdir
        decide
      · obtain rfl : adds = true := hdir
        cases commuted <;> decide
    · rintro ⟨hpos, hs⟩
      cases up
      · simp only [Bool.false_eq_true, ↓reduceIte] at hs
        obtain ⟨hs1, hsd⟩ := hs
        unfold shrinksAt at hs1 hsd
        rw [evalStep_66_exact adds commuted delta 1 (by omega)] at hs1
        rw [evalStep_66_exact adds commuted delta (delta.toInt + 3) (by omega)] at hsd
        simp only [Bool.and_eq_true, decide_eq_true_eq] at hs1 hsd
        cases adds <;> cases commuted <;> simp at hs1 hsd <;>
          first
          | omega
          | obtain rfl : delta = 1 := Int64Facts.eq_toInt.mpr (by omega)
            decide
      · simp only [↓reduceIte] at hs
        obtain ⟨hs0, hs2⟩ := hs
        unfold shrinksAt at hs0 hs2
        rw [evalStep_66_exact adds commuted delta 0 (by omega)] at hs0
        rw [evalStep_66_exact adds commuted delta 2 (by omega)] at hs2
        simp only [Bool.and_eq_true, decide_eq_true_eq] at hs0 hs2
        cases adds <;> cases commuted <;> simp at hs0 hs2 <;>
          first
          | omega
          | obtain rfl : delta = 1 := Int64Facts.eq_toInt.mpr (by omega)
            decide
  refine ⟨hiff, ?_, ?_⟩
  · constructor
    · rintro ⟨hok, hord⟩
      refine ⟨hiff.mp hok, hord, ?_⟩
      obtain ⟨rfl, hdir⟩ := allowed_step hok
      cases up
      · simp only [Bool.false_eq_true, ↓reduceIte] at hdir hord ⊢
        obtain ⟨rfl, rfl⟩ := hdir
        rw [h1]
        have ⟨ec, ic⟩ := evalStep_unit_down hw signed .checked hp hb hord
        have ⟨ew, _⟩ := evalStep_unit_down hw signed .wrapping hp hb hord
        have ⟨es, _⟩ := evalStep_unit_down hw signed .saturating hp hb hord
        have hshr : (b - (p - 1)).natAbs < (b - p).natAbs := by omega
        unfold allModesStep shrinksAt
        rw [ec, ew, es]
        simp [ic, hshr]
      · simp only [↓reduceIte] at hdir hord ⊢
        subst hdir
        rw [h1]
        have ⟨ec, ic⟩ := evalStep_unit_up hw signed .checked commuted hp hb hord
        have ⟨ew, _⟩ := evalStep_unit_up hw signed .wrapping commuted hp hb hord
        have ⟨es, _⟩ := evalStep_unit_up hw signed .saturating commuted hp hb hord
        have hshr : (b - (p + 1)).natAbs < (b - p).natAbs := by omega
        unfold allModesStep shrinksAt
        rw [ec, ew, es]
        simp [ic, hshr]
    · rintro ⟨hwit, hord, _⟩
      exact ⟨hiff.mpr hwit, hord⟩
  · constructor
    · intro hok
      refine ⟨hiff.mp hok, ?_⟩
      obtain ⟨rfl, hdir⟩ := allowed_step hok
      cases up
      · simp only [Bool.false_eq_true, ↓reduceIte] at hdir ⊢
        obtain ⟨rfl, rfl⟩ := hdir
        rw [h1]
        exact ⟨walk_reaches_down h8 signed .checked hb8 _ _ hp8 (Nat.le_refl _),
               walk_reaches_down h8 signed .wrapping hb8 _ _ hp8 (Nat.le_refl _),
               walk_reaches_down h8 signed .saturating hb8 _ _ hp8 (Nat.le_refl _)⟩
      · simp only [↓reduceIte] at hdir ⊢
        subst hdir
        rw [h1]
        exact ⟨walk_reaches_up h8 signed .checked commuted hb8 _ _ hp8 (Nat.le_refl _),
               walk_reaches_up h8 signed .wrapping commuted hb8 _ _ hp8 (Nat.le_refl _),
               walk_reaches_up h8 signed .saturating commuted hb8 _ _ hp8 (Nat.le_refl _)⟩
    · rintro ⟨hwit, _⟩
      exact hiff.mpr hwit

end types.BoundedRulesProofs
