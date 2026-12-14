/- [VERIFY-KERNEL-ONLY] [VERIFY-EFFECTS-CALLER] [VERIFY-EFFECTS-HANDLER]
Formal soundness proofs for `@osprey/bounded` interval arithmetic and
interval effect-contract boundaries:
  - `src/osprey/examples/disciplines/bounded/src/bounds.ospml`:
    `literal`, `covers`, `add`, `subtract`, and `multiply` (both the 4-corner
    hull `min4`/`max4` and exact equivalence to `bounds.ospml`'s list-fold
    `numbers`/`absorb`/`lowest`/`highest`/`head` implementation, including
    `Int64` checked-arithmetic overflow rejection matching `[ARITH-EFFECT]`
    `0037-ArithmeticEffects.md`).
  - Operational semantics of contracted algebraic effects (`perform`, `handle`,
    `control once` `resume`, and `control abort`), proving that static
    `covers` discharge at caller and handler boundaries prevents runtime
    contract violations and guarantees continuation postconditions.

Axiom footprint: pure Lean 4 core (`Init` only, zero `sorry`, zero
`native_decide`, zero `Classical.choice`, zero `Quot.sound`); theorems over
`Int` order depend only on `propext` (from `Init.Data.Int`), and every
theorem is exported via `lean4export` and replayed in Osprey's proof kernel
across GC, ARC, and Wasm32 by `scripts/proof/bounded-intervals-ir-lean.sh`
alongside `EmittedBoundedIntervals.lean`, which verifies the actual compiled
LLVM IR of `bounds.ospml` and rejects live source mutations.
-/

namespace BoundedIntervals

def int64Min : Int := -9223372036854775808
def int64Max : Int := 9223372036854775807
def InInt64 (x : Int) : Prop := int64Min ≤ x ∧ x ≤ int64Max
def inInt64Bool (x : Int) : Bool := decide (int64Min ≤ x) && decide (x ≤ int64Max)

theorem inInt64Bool_eq_true (x : Int) : inInt64Bool x = true ↔ InInt64 x := by
  unfold inInt64Bool InInt64
  simp [Bool.and_eq_true, decide_eq_true_eq]

def checkedAdd (x y : Int) : Option Int :=
  if inInt64Bool (x + y) then some (x + y) else none

def checkedSub (x y : Int) : Option Int :=
  if inInt64Bool (x - y) then some (x - y) else none

def checkedMul (x y : Int) : Option Int :=
  if inInt64Bool (x * y) then some (x * y) else none

/-- Model of `Words::Bound` (`words.ospml`). -/
structure Bound where
  lo : Int
  hi : Int
  deriving DecidableEq, Repr

/-- Model of `Words::Interval` (`words.ospml`). -/
inductive Interval where
  | known (b : Bound)
  | unknown
  deriving DecidableEq, Repr

/-- Model of `Words::Corners` (`words.ospml`). -/
inductive Corners where
  | present (values : List Int)
  | missing
  deriving DecidableEq, Repr

def Member (x : Int) (b : Bound) : Prop := b.lo ≤ x ∧ x ≤ b.hi
def WellFormed (b : Bound) : Prop := b.lo ≤ b.hi
def literal (n : Int) : Bound := ⟨n, n⟩
def covers (outer inner : Bound) : Bool :=
  decide (outer.lo ≤ inner.lo) && decide (inner.hi ≤ outer.hi)
def min4 (a b c d : Int) : Int := min (min a b) (min c d)
def max4 (a b c d : Int) : Int := max (max a b) (max c d)

def span (low high : Option Int) : Interval :=
  match low, high with
  | some lo, some hi => .known ⟨lo, hi⟩
  | _, _ => .unknown

def add (a b : Bound) : Interval := span (checkedAdd a.lo b.lo) (checkedAdd a.hi b.hi)
def subtract (a b : Bound) : Interval := span (checkedSub a.lo b.hi) (checkedSub a.hi b.lo)

/-- Algebraic 4-corner hull model of `Bounds::multiply`. -/
def multiply (a b : Bound) : Interval :=
  match checkedMul a.lo b.lo, checkedMul a.lo b.hi,
        checkedMul a.hi b.lo, checkedMul a.hi b.hi with
  | some c1, some c2, some c3, some c4 =>
      .known ⟨min4 c1 c2 c3 c4, max4 c1 c2 c3 c4⟩
  | _, _, _, _ => .unknown

/-! ### Exact list-fold mirror of `bounds.ospml` (`absorb`, `numbers`, `head`, `lowest`, `highest`) -/

/-- Exact mirror of `Bounds::head` (`bounds.ospml:49-51`). -/
def headVal (values : List Int) : Int :=
  match values with
  | [] => 0
  | first :: _ => first

/-- Exact mirror of `Bounds::lowest` (`bounds.ospml:43-44`). -/
def lowestVal (values : List Int) : Int :=
  values.foldl min (headVal values)

/-- Exact mirror of `Bounds::highest` (`bounds.ospml:46-47`). -/
def highestVal (values : List Int) : Int :=
  values.foldl max (headVal values)

/-- Exact mirror of `Bounds::absorb` (`bounds.ospml:37-41`). -/
def absorbCorner (found : Corners) (res : Option Int) : Corners :=
  match found, res with
  | .present values, some v => .present (values ++ [v])
  | _, _ => .missing

/-- Exact mirror of `Bounds::numbers` (`bounds.ospml:35`). -/
def numbersFold (results : List (Option Int)) : Corners :=
  results.foldl absorbCorner (.present [])

/-- Exact mirror of `Bounds::multiply` (`bounds.ospml:20-28`). -/
def multiplyListFold (a b : Bound) : Interval :=
  let corners := [
    checkedMul a.lo b.lo,
    checkedMul a.lo b.hi,
    checkedMul a.hi b.lo,
    checkedMul a.hi b.hi]
  match numbersFold corners with
  | .present products => .known ⟨lowestVal products, highestVal products⟩
  | .missing => .unknown

/-! ### Helper arithmetic lemmas -/

private theorem int_in_range_of_bounds {lo hi x : Int}
    (hlo : InInt64 lo) (hhi : InInt64 hi) (hmem : lo ≤ x ∧ x ≤ hi) :
    InInt64 x :=
  ⟨Int.le_trans hlo.1 hmem.1, Int.le_trans hmem.2 hhi.2⟩

private theorem checkedOp_some_iff (v z : Int) :
    (if inInt64Bool v then some v else none) = some z ↔ InInt64 v ∧ z = v := by
  cases h : inInt64Bool v
  · simp [← inInt64Bool_eq_true, h]
  · simp [← inInt64Bool_eq_true, h, eq_comm]

private theorem checkedMul_some_iff (x y z : Int) :
    checkedMul x y = some z ↔ InInt64 (x * y) ∧ z = x * y := checkedOp_some_iff (x * y) z

private theorem span_sound {loV hiV v : Int} {out : Bound}
    (hspan : span (if inInt64Bool loV then some loV else none)
                  (if inInt64Bool hiV then some hiV else none) = .known out)
    (hbounds : loV ≤ v ∧ v ≤ hiV) :
    (if inInt64Bool v then some v else none) = some v ∧ Member v out ∧ WellFormed out := by
  cases hlo : (if inInt64Bool loV then some loV else none) with
  | none => simp [span, hlo] at hspan
  | some lo =>
    cases hhi : (if inInt64Bool hiV then some hiV else none) with
    | none => simp [span, hlo, hhi] at hspan
    | some hi =>
      simp [span, hlo, hhi] at hspan
      subst hspan
      have hlo' := (checkedOp_some_iff loV lo).mp hlo
      have hhi' := (checkedOp_some_iff hiV hi).mp hhi
      have hmem : Member v ⟨lo, hi⟩ := by rw [hlo'.2, hhi'.2]; exact hbounds
      have hin : InInt64 v := int_in_range_of_bounds (hlo'.2 ▸ hlo'.1) (hhi'.2 ▸ hhi'.1) hmem
      exact ⟨(checkedOp_some_iff v v).mpr ⟨hin, rfl⟩, hmem, Int.le_trans hmem.1 hmem.2⟩

private theorem min_le_both {a b x : Int} (h : a ≤ x ∨ b ≤ x) : min a b ≤ x := by
  cases h with
  | inl ha => exact Int.le_trans (Int.min_le_left a b) ha
  | inr hb => exact Int.le_trans (Int.min_le_right a b) hb

private theorem le_max_both {a b x : Int} (h : x ≤ a ∨ x ≤ b) : x ≤ max a b := by
  cases h with
  | inl ha => exact Int.le_trans ha (Int.le_max_left a b)
  | inr hb => exact Int.le_trans hb (Int.le_max_right a b)

private theorem min4_le_1 (a b c d : Int) : min4 a b c d ≤ a :=
  Int.le_trans (Int.min_le_left _ _) (Int.min_le_left _ _)

private theorem le_max4_1 (a b c d : Int) : a ≤ max4 a b c d :=
  Int.le_trans (Int.le_max_left _ _) (Int.le_max_left _ _)

private theorem min4_inInt64 {a b c d : Int}
    (ha : InInt64 a) (hb : InInt64 b) (hc : InInt64 c) (hd : InInt64 d) :
    InInt64 (min4 a b c d) := by
  have hlo : int64Min ≤ min4 a b c d := by
    unfold min4
    exact Int.le_min.mpr ⟨Int.le_min.mpr ⟨ha.1, hb.1⟩, Int.le_min.mpr ⟨hc.1, hd.1⟩⟩
  exact ⟨hlo, Int.le_trans (min4_le_1 a b c d) ha.2⟩

private theorem max4_inInt64 {a b c d : Int}
    (ha : InInt64 a) (hb : InInt64 b) (hc : InInt64 c) (hd : InInt64 d) :
    InInt64 (max4 a b c d) := by
  have hhi : max4 a b c d ≤ int64Max := by
    unfold max4
    exact Int.max_le.mpr ⟨Int.max_le.mpr ⟨ha.2, hb.2⟩, Int.max_le.mpr ⟨hc.2, hd.2⟩⟩
  exact ⟨Int.le_trans ha.1 (le_max4_1 a b c d), hhi⟩

private theorem mul_between_left {lo hi x y : Int} (hx : lo ≤ x ∧ x ≤ hi) :
    min (lo * y) (hi * y) ≤ x * y ∧ x * y ≤ max (lo * y) (hi * y) := by
  by_cases hy : 0 ≤ y
  · have h1 : lo * y ≤ x * y := Int.mul_le_mul_of_nonneg_right hx.1 hy
    have h2 : x * y ≤ hi * y := Int.mul_le_mul_of_nonneg_right hx.2 hy
    exact ⟨min_le_both (Or.inl h1), le_max_both (Or.inr h2)⟩
  · have hy' : y ≤ 0 := Int.le_of_lt (Int.lt_of_not_ge hy)
    have h1 : hi * y ≤ x * y := Int.mul_le_mul_of_nonpos_right hx.2 hy'
    have h2 : x * y ≤ lo * y := Int.mul_le_mul_of_nonpos_right hx.1 hy'
    exact ⟨min_le_both (Or.inr h1), le_max_both (Or.inl h2)⟩

private theorem mul_between_right {lo hi x y : Int} (hy : lo ≤ y ∧ y ≤ hi) :
    min (x * lo) (x * hi) ≤ x * y ∧ x * y ≤ max (x * lo) (x * hi) := by
  have h := mul_between_left (lo := lo) (hi := hi) (x := y) (y := x) hy
  rw [Int.mul_comm lo x, Int.mul_comm hi x, Int.mul_comm y x] at h
  exact h

/-- Bilinear 4-corner hull bound. -/
theorem mul_in_four_corners (a b : Bound) (x y : Int)
    (hx : Member x a) (hy : Member y b) :
    min4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi) ≤ x * y ∧
    x * y ≤ max4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi) := by
  have hxy := mul_between_left hx (y := y)
  have hlo := mul_between_right hy (x := a.lo)
  have hhi := mul_between_right hy (x := a.hi)
  have lower : min4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi) ≤ x * y := by
    have h1 : min4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi) ≤ a.lo * y :=
      Int.le_trans (Int.min_le_left _ _) hlo.1
    have h2 : min4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi) ≤ a.hi * y :=
      Int.le_trans (Int.min_le_right _ _) hhi.1
    exact Int.le_trans (Int.le_min.mpr ⟨h1, h2⟩) hxy.1
  have upper : x * y ≤ max4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi) := by
    have h1 : a.lo * y ≤ max4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi) :=
      Int.le_trans hlo.2 (Int.le_max_left _ _)
    have h2 : a.hi * y ≤ max4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi) :=
      Int.le_trans hhi.2 (Int.le_max_right _ _)
    exact Int.le_trans hxy.2 (Int.max_le.mpr ⟨h1, h2⟩)
  exact ⟨lower, upper⟩

private theorem my_min_self (a : Int) : min a a = a :=
  Int.le_antisymm (Int.min_le_left a a) (Int.le_min.mpr ⟨Int.le_refl a, Int.le_refl a⟩)

private theorem my_max_self (a : Int) : max a a = a :=
  Int.le_antisymm (Int.max_le.mpr ⟨Int.le_refl a, Int.le_refl a⟩) (Int.le_max_left a a)

private theorem my_min_assoc (a b c : Int) : min (min a b) c = min a (min b c) :=
  Int.le_antisymm
    (Int.le_min.mpr
      ⟨Int.le_trans (Int.min_le_left _ _) (Int.min_le_left _ _),
       Int.le_min.mpr ⟨Int.le_trans (Int.min_le_left _ _) (Int.min_le_right _ _),
                       Int.min_le_right _ _⟩⟩)
    (Int.le_min.mpr
      ⟨Int.le_min.mpr ⟨Int.min_le_left _ _,
                       Int.le_trans (Int.min_le_right _ _) (Int.min_le_left _ _)⟩,
       Int.le_trans (Int.min_le_right _ _) (Int.min_le_right _ _)⟩)

private theorem my_max_assoc (a b c : Int) : max (max a b) c = max a (max b c) :=
  Int.le_antisymm
    (Int.max_le.mpr
      ⟨Int.max_le.mpr ⟨Int.le_max_left _ _,
                       Int.le_trans (Int.le_max_left _ _) (Int.le_max_right _ _)⟩,
       Int.le_trans (Int.le_max_right _ _) (Int.le_max_right _ _)⟩)
    (Int.max_le.mpr
      ⟨Int.le_trans (Int.le_max_left _ _) (Int.le_max_left _ _),
       Int.max_le.mpr ⟨Int.le_trans (Int.le_max_right _ _) (Int.le_max_left _ _),
                       Int.le_max_right _ _⟩⟩)

/-- Equivalence between `bounds.ospml`'s list-folding `multiply` (`numbers`,
`lowest`, `highest`, `head`) and the algebraic 4-corner hull `min4`/`max4`. -/
theorem multiply_listFold_eq_multiply (a b : Bound) :
    multiplyListFold a b = multiply a b := by
  unfold multiplyListFold multiply numbersFold absorbCorner lowestVal highestVal headVal min4 max4
  cases checkedMul a.lo b.lo with
  | none => rfl
  | some c1 =>
    cases checkedMul a.lo b.hi with
    | none => rfl
    | some c2 =>
      cases checkedMul a.hi b.lo with
      | none => rfl
      | some c3 =>
        cases checkedMul a.hi b.hi with
        | none => rfl
        | some c4 =>
          simp only [List.foldl, List.nil_append, List.cons_append]
          congr 1
          congr 1
          · rw [my_min_self, my_min_assoc]
          · rw [my_max_self, my_max_assoc]

/-! ### Core `@osprey/bounded` Soundness Theorems -/

/-- `Bounds::literal n` contains `n` and is well-formed. -/
theorem literal_sound (n : Int) : Member n (literal n) ∧ WellFormed (literal n) :=
  ⟨⟨Int.le_refl n, Int.le_refl n⟩, Int.le_refl n⟩

/-- `Bounds::covers` is reflexive. -/
theorem covers_refl (b : Bound) : covers b b = true := by
  unfold covers
  simp [Int.le_refl]

/-- `Bounds::covers` is transitive. -/
theorem covers_trans (a b c : Bound)
    (hab : covers a b = true) (hbc : covers b c = true) :
    covers a c = true := by
  unfold covers at *
  simp only [Bool.and_eq_true, decide_eq_true_eq] at *
  exact ⟨Int.le_trans hab.1 hbc.1, Int.le_trans hbc.2 hab.2⟩

/-- `Bounds::covers` soundly implies interval membership inclusion. -/
theorem covers_sound (outer inner : Bound) (x : Int)
    (hcov : covers outer inner = true) (hmem : Member x inner) :
    Member x outer := by
  unfold covers at hcov
  simp only [Bool.and_eq_true, decide_eq_true_eq] at hcov
  exact ⟨Int.le_trans hcov.1 hmem.1, Int.le_trans hmem.2 hcov.2⟩

/-- `Bounds::add` is sound and proves `Int64` overflow freedom for all members. -/
theorem add_sound (a b out : Bound) (x y : Int)
    (hx : Member x a) (hy : Member y b)
    (hadd : add a b = .known out) :
    checkedAdd x y = some (x + y) ∧ Member (x + y) out ∧ WellFormed out :=
  span_sound hadd ⟨Int.add_le_add hx.1 hy.1, Int.add_le_add hx.2 hy.2⟩

/-- `Bounds::subtract` is sound and proves `Int64` overflow freedom for all members. -/
theorem subtract_sound (a b out : Bound) (x y : Int)
    (hx : Member x a) (hy : Member y b)
    (hsub : subtract a b = .known out) :
    checkedSub x y = some (x - y) ∧ Member (x - y) out ∧ WellFormed out :=
  span_sound hsub ⟨Int.add_le_add hx.1 (Int.neg_le_neg hy.2), Int.add_le_add hx.2 (Int.neg_le_neg hy.1)⟩

/-- `Bounds::multiply` 4-corner hull is sound and proves `Int64` overflow freedom. -/
theorem multiply_sound (a b out : Bound) (x y : Int)
    (hx : Member x a) (hy : Member y b)
    (hmul : multiply a b = .known out) :
    checkedMul x y = some (x * y) ∧ Member (x * y) out ∧ WellFormed out := by
  unfold multiply at hmul
  cases h1 : checkedMul a.lo b.lo with
  | none => simp [h1] at hmul
  | some c1 =>
    cases h2 : checkedMul a.lo b.hi with
    | none => simp [h1, h2] at hmul
    | some c2 =>
      cases h3 : checkedMul a.hi b.lo with
      | none => simp [h1, h2, h3] at hmul
      | some c3 =>
        cases h4 : checkedMul a.hi b.hi with
        | none => simp [h1, h2, h3, h4] at hmul
        | some c4 =>
          simp [h1, h2, h3, h4] at hmul
          subst hmul
          have h1' := (checkedMul_some_iff _ _ _).mp h1
          have h2' := (checkedMul_some_iff _ _ _).mp h2
          have h3' := (checkedMul_some_iff _ _ _).mp h3
          have h4' := (checkedMul_some_iff _ _ _).mp h4
          have hcorners := mul_in_four_corners a b x y hx hy
          have hmem : Member (x * y) ⟨min4 c1 c2 c3 c4, max4 c1 c2 c3 c4⟩ := by
            rw [h1'.2, h2'.2, h3'.2, h4'.2]
            exact hcorners
          have hwf : WellFormed ⟨min4 c1 c2 c3 c4, max4 c1 c2 c3 c4⟩ :=
            Int.le_trans hmem.1 hmem.2
          have hin : InInt64 (x * y) := by
            have hminIn : InInt64 (min4 c1 c2 c3 c4) := by
              rw [h1'.2, h2'.2, h3'.2, h4'.2]
              exact min4_inInt64 h1'.1 h2'.1 h3'.1 h4'.1
            have hmaxIn : InInt64 (max4 c1 c2 c3 c4) := by
              rw [h1'.2, h2'.2, h3'.2, h4'.2]
              exact max4_inInt64 h1'.1 h2'.1 h3'.1 h4'.1
            exact int_in_range_of_bounds hminIn hmaxIn hmem
          have hchk : checkedMul x y = some (x * y) :=
            (checkedMul_some_iff x y (x * y)).mpr ⟨hin, rfl⟩
          exact ⟨hchk, hmem, hwf⟩

/-- Soundness transferred directly to `bounds.ospml`'s list-fold `multiplyListFold`. -/
theorem multiplyListFold_sound (a b out : Bound) (x y : Int)
    (hx : Member x a) (hy : Member y b)
    (hmul : multiplyListFold a b = .known out) :
    checkedMul x y = some (x * y) ∧ Member (x * y) out ∧ WellFormed out := by
  rw [multiply_listFold_eq_multiply] at hmul
  exact multiply_sound a b out x y hx hy hmul

/-- Overflow in any corner forces `Bounds::multiply` to return `Interval.unknown`. -/
theorem multiply_overflow_rejects (a b : Bound)
    (hov : checkedMul a.lo b.lo = none ∨ checkedMul a.lo b.hi = none ∨
           checkedMul a.hi b.lo = none ∨ checkedMul a.hi b.hi = none) :
    multiply a b = .unknown := by
  unfold multiply
  rcases hov with h | h | h | h
  · simp [h]
  · cases checkedMul a.lo b.lo <;> simp [h]
  · cases checkedMul a.lo b.lo <;> cases checkedMul a.lo b.hi <;> simp [h]
  · cases checkedMul a.lo b.lo <;> cases checkedMul a.lo b.hi <;>
    cases checkedMul a.hi b.lo <;> simp [h]

/-! ### Operational Semantics of Contracted Algebraic Effects (`perform` / `handle` / `resume` / `abort`) -/

/-- Contract attached to a single algebraic effect operation (`@requires` / `@ensures`). -/
structure EffectContract where
  req : Bound
  ens : Bound
  deriving DecidableEq, Repr

/-- Handler arm action for a single-shot algebraic effect (`control once` vs `control abort`). -/
inductive HandlerArm where
  /-- Computes `res = body arg` and resumes the delimited continuation with `res`. -/
  | resume (body : Int → Int)
  /-- Aborts the delimited continuation and returns `fallback arg` from `handle`. -/
  | abort (fallback : Int → Int)

/-- Small algebraic-effect computation tree under a `handle` block. -/
inductive EffectExpr where
  | ret (value : Int)
  | perform (arg : Int) (cont : Int → EffectExpr)

/-- Runtime outcome of evaluating a contracted `handle` expression with dynamic monitors. -/
inductive EvalOutcome where
  | ok (value : Int)
  | reqViolation (badArg : Int)
  | ensViolation (badRes : Int)
  deriving DecidableEq, Repr

/-- Runtime-monitored big-step evaluation of `handle contract arm expr`.
Checks `@requires` before every `perform` and `@ensures` before every `resume(v)`.
`control abort` bypasses `@ensures` and exits `handle` directly. -/
def evalHandled (c : EffectContract) (arm : HandlerArm) : EffectExpr → EvalOutcome
  | .ret v => .ok v
  | .perform arg cont =>
      if decide (c.req.lo ≤ arg ∧ arg ≤ c.req.hi) then
        match arm with
        | .abort fallback => .ok (fallback arg)
        | .resume body =>
            let res := body arg
            if decide (c.ens.lo ≤ res ∧ res ≤ c.ens.hi) then
              evalHandled c arm (cont res)
            else
              .ensViolation res
      else
        .reqViolation arg

/-- Static validity of a computation `expr` under contract `c`: every `perform`
argument is statically bounded by `argB` with `covers c.req argB = true`, and
continuations assume `Member res c.ens` to produce a value in `outB`. -/
inductive StaticValid (c : EffectContract) (outB : Bound) : EffectExpr → Prop where
  | ret (v : Int) (hv : Member v outB) : StaticValid c outB (.ret v)
  | perform (arg : Int) (argB : Bound) (cont : Int → EffectExpr)
      (harg : Member arg argB)
      (hreq : covers c.req argB = true)
      (hcont : ∀ res, Member res c.ens → StaticValid c outB (cont res)) :
      StaticValid c outB (.perform arg cont)

/-- Static validity of a handler arm against contract `c` and overall `handle`
output bound `outB`. -/
def HandlerValid (c : EffectContract) (outB : Bound) : HandlerArm → Prop
  | .resume body =>
      ∃ retB, covers c.ens retB = true ∧ ∀ x, Member x c.req → Member (body x) retB
  | .abort fallback =>
      ∃ abortB, covers outB abortB = true ∧ ∀ x, Member x c.req → Member (fallback x) abortB

/-- Soundness of contracted algebraic effect handling (`[VERIFY-EFFECTS-CALLER]` &
`[VERIFY-EFFECTS-HANDLER]`): any statically verified `perform` body executed under
any statically verified `resume` or `abort` handler arm NEVER triggers a runtime
`@requires` or `@ensures` violation and always returns a value inside `outB`. -/
theorem effect_handle_sound (c : EffectContract) (outB : Bound)
    (arm : HandlerArm) (expr : EffectExpr)
    (hexpr : StaticValid c outB expr)
    (harm : HandlerValid c outB arm) :
    ∃ v, evalHandled c arm expr = .ok v ∧ Member v outB := by
  induction hexpr with
  | ret v hv =>
      exact ⟨v, rfl, hv⟩
  | perform arg argB cont harg hreq _ ih =>
      have hargReq : Member arg c.req := covers_sound c.req argB arg hreq harg
      have hdecReq : decide (c.req.lo ≤ arg ∧ arg ≤ c.req.hi) = true :=
        decide_eq_true hargReq
      cases arm with
      | abort fallback =>
          rcases harm with ⟨abortB, hcovAbort, hfb⟩
          have hmem : Member (fallback arg) outB :=
            covers_sound outB abortB (fallback arg) hcovAbort (hfb arg hargReq)
          refine ⟨fallback arg, ?_, hmem⟩
          simp [evalHandled, hdecReq]
      | resume body =>
          rcases harm with ⟨retB, hcovEns, hbody⟩
          have hresEns : Member (body arg) c.ens :=
            covers_sound c.ens retB (body arg) hcovEns (hbody arg hargReq)
          have hdecEns : decide (c.ens.lo ≤ body arg ∧ body arg ≤ c.ens.hi) = true :=
            decide_eq_true hresEns
          rcases ih (body arg) hresEns with ⟨v, heval, hv⟩
          refine ⟨v, ?_, hv⟩
          simp [evalHandled, hdecReq, hdecEns, heval]

end BoundedIntervals
