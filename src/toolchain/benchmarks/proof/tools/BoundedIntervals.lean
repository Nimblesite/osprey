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

/-! ### Builtin Interval Soundness Theorems (`#603` / Perception builtins, pure `Init` only) -/

/-- Exact 64-bit signed saturation clamping matching `osprey-codegen/src/arithmetic.rs::total`. -/
def clampInt64 (x : Int) : Int := max int64Min (min int64Max x)

def satAdd (x y : Int) : Int := clampInt64 (x + y)
def satSub (x y : Int) : Int := clampInt64 (x - y)
def satMul (x y : Int) : Int := clampInt64 (x * y)

def satAddBound (a b : Bound) : Bound := ⟨satAdd a.lo b.lo, satAdd a.hi b.hi⟩
def satSubBound (a b : Bound) : Bound := ⟨satSub a.lo b.hi, satSub a.hi b.lo⟩
def satMulBound (a b : Bound) : Bound :=
  ⟨min4 (satMul a.lo b.lo) (satMul a.lo b.hi) (satMul a.hi b.lo) (satMul a.hi b.hi),
   max4 (satMul a.lo b.lo) (satMul a.lo b.hi) (satMul a.hi b.lo) (satMul a.hi b.hi)⟩

def minBound (a b : Bound) : Bound := ⟨min a.lo b.lo, min a.hi b.hi⟩
def maxBound (a b : Bound) : Bound := ⟨max a.lo b.lo, max a.hi b.hi⟩
def minUnknownBound (a : Bound) : Bound := ⟨int64Min, a.hi⟩
def maxUnknownBound (a : Bound) : Bound := ⟨a.lo, int64Max⟩
def lengthBound : Bound := ⟨0, int64Max⟩

/-- Interval of truncated integer division `Int.tdiv` (LLVM `sdiv`) for any dividend
    interval `a` and strictly positive divisor interval `b` (`1 ≤ b.lo`). -/
def intDivBound (a b : Bound) : Interval :=
  if decide (1 ≤ b.lo) && decide (b.lo ≤ b.hi) then
    .known ⟨min (Int.tdiv a.lo b.lo) (Int.tdiv a.lo b.hi),
            max (Int.tdiv a.hi b.lo) (Int.tdiv a.hi b.hi)⟩
  else
    .unknown

/-- Interval of bitwise AND (`Int64.land`) when both intervals are non-negative (`[0, min a.hi b.hi]`). -/
def bitAndBothBound (a b : Bound) : Interval :=
  if decide (0 ≤ a.lo) && decide (0 ≤ b.lo) then
    .known ⟨0, min a.hi b.hi⟩
  else
    .unknown

/-- Interval of bitwise AND (`Int64.land`) when one operand is non-negative (`[0, k.hi]`),
    holding for ANY signed 64-bit peer (even negative or unknown). -/
def bitAndOneBound (k : Bound) : Interval :=
  if decide (0 ≤ k.lo) then .known ⟨0, k.hi⟩ else .unknown

/-- Exact model of Osprey's total `shiftRight` (`osprey-codegen/src/arithmetic/math.rs::total_shift`):
    arithmetic shift right for `0 ≤ y < 64`, and `0` (for `x ≥ 0`) or `-1` (for `x < 0`) otherwise. -/
def totalShiftRight (x y : Int) : Int :=
  if 0 ≤ y ∧ y < 64 then
    Int.fdiv x (Int.ofNat (2 ^ y.toNat))
  else if x < 0 then -1 else 0

/-- Tight interval of `shiftRight` when `a.lo ≥ 0` and `0 ≤ b.lo ≤ b.hi ≤ 63`. -/
def shiftRightTightBound (a b : Bound) : Interval :=
  if decide (0 ≤ a.lo) && decide (0 ≤ b.lo) && decide (b.lo ≤ b.hi) && decide (b.hi ≤ 63) then
    .known ⟨Int.fdiv a.lo (Int.ofNat (2 ^ b.hi.toNat)),
            Int.fdiv a.hi (Int.ofNat (2 ^ b.lo.toNat))⟩
  else
    .unknown

/-- Total interval of `shiftRight` when `a.lo ≥ 0` for ANY shift count `y` (even negative, ≥ 64, or unknown). -/
def shiftRightNonnegBound (a : Bound) : Interval :=
  if decide (0 ≤ a.lo) then .known ⟨0, a.hi⟩ else .unknown

/-- Interval of truncated remainder `%` (`Int.tmod`) for non-negative dividend and positive divisor. -/
def remNonnegBound (a b : Bound) : Interval :=
  if decide (0 ≤ a.lo) && decide (1 ≤ b.lo) && decide (b.lo ≤ b.hi) then
    .known ⟨0, min a.hi (b.hi - 1)⟩
  else
    .unknown

def joinBound (a b : Bound) : Bound := ⟨min a.lo b.lo, max a.hi b.hi⟩

def intersectBound (a b : Bound) : Interval :=
  if decide (max a.lo b.lo ≤ min a.hi b.hi) then
    .known ⟨max a.lo b.lo, min a.hi b.hi⟩
  else
    .unknown

private theorem int64Min_le_max : int64Min ≤ int64Max := by decide

theorem clampInt64_inInt64 (x : Int) : InInt64 (clampInt64 x) := by
  unfold clampInt64 InInt64
  refine ⟨Int.le_max_left _ _, Int.max_le.mpr ⟨int64Min_le_max, Int.min_le_left _ _⟩⟩

theorem clampInt64_mono {x y : Int} (h : x ≤ y) : clampInt64 x ≤ clampInt64 y := by
  unfold clampInt64
  have hmin : min int64Max x ≤ min int64Max y :=
    Int.le_min.mpr ⟨Int.min_le_left _ _, Int.le_trans (Int.min_le_right _ _) h⟩
  exact Int.max_le.mpr ⟨Int.le_max_left _ _, Int.le_trans hmin (Int.le_max_right _ _)⟩

private theorem clampInt64_min (x y : Int) :
    clampInt64 (min x y) = min (clampInt64 x) (clampInt64 y) := by
  by_cases h : x ≤ y
  · have h1 : min x y = x := Int.le_antisymm (Int.min_le_left _ _) (Int.le_min.mpr ⟨Int.le_refl _, h⟩)
    have hc : clampInt64 x ≤ clampInt64 y := clampInt64_mono h
    have h2 : min (clampInt64 x) (clampInt64 y) = clampInt64 x :=
      Int.le_antisymm (Int.min_le_left _ _) (Int.le_min.mpr ⟨Int.le_refl _, hc⟩)
    rw [h1, h2]
  · have hyx : y ≤ x := Int.le_of_lt (Int.lt_of_not_ge h)
    have h1 : min x y = y := Int.le_antisymm (Int.min_le_right _ _) (Int.le_min.mpr ⟨hyx, Int.le_refl _⟩)
    have hc : clampInt64 y ≤ clampInt64 x := clampInt64_mono hyx
    have h2 : min (clampInt64 x) (clampInt64 y) = clampInt64 y :=
      Int.le_antisymm (Int.min_le_right _ _) (Int.le_min.mpr ⟨hc, Int.le_refl _⟩)
    rw [h1, h2]

private theorem clampInt64_max (x y : Int) :
    clampInt64 (max x y) = max (clampInt64 x) (clampInt64 y) := by
  by_cases h : x ≤ y
  · have h1 : max x y = y := Int.le_antisymm (Int.max_le.mpr ⟨h, Int.le_refl _⟩) (Int.le_max_right _ _)
    have hc : clampInt64 x ≤ clampInt64 y := clampInt64_mono h
    have h2 : max (clampInt64 x) (clampInt64 y) = clampInt64 y :=
      Int.le_antisymm (Int.max_le.mpr ⟨hc, Int.le_refl _⟩) (Int.le_max_right _ _)
    rw [h1, h2]
  · have hyx : y ≤ x := Int.le_of_lt (Int.lt_of_not_ge h)
    have h1 : max x y = x := Int.le_antisymm (Int.max_le.mpr ⟨Int.le_refl _, hyx⟩) (Int.le_max_left _ _)
    have hc : clampInt64 y ≤ clampInt64 x := clampInt64_mono hyx
    have h2 : max (clampInt64 x) (clampInt64 y) = clampInt64 x :=
      Int.le_antisymm (Int.max_le.mpr ⟨Int.le_refl _, hc⟩) (Int.le_max_left _ _)
    rw [h1, h2]

/-- Soundness of `satAdd` interval rule. -/
theorem satAdd_sound (a b : Bound) (x y : Int) (hx : Member x a) (hy : Member y b) :
    Member (satAdd x y) (satAddBound a b) ∧ InInt64 (satAdd x y) ∧ WellFormed (satAddBound a b) := by
  have hlo : satAdd a.lo b.lo ≤ satAdd x y := clampInt64_mono (Int.add_le_add hx.1 hy.1)
  have hhi : satAdd x y ≤ satAdd a.hi b.hi := clampInt64_mono (Int.add_le_add hx.2 hy.2)
  exact ⟨⟨hlo, hhi⟩, clampInt64_inInt64 _, Int.le_trans hlo hhi⟩

/-- Soundness of `satSub` interval rule. -/
theorem satSub_sound (a b : Bound) (x y : Int) (hx : Member x a) (hy : Member y b) :
    Member (satSub x y) (satSubBound a b) ∧ InInt64 (satSub x y) ∧ WellFormed (satSubBound a b) := by
  have hlo : satSub a.lo b.hi ≤ satSub x y :=
    clampInt64_mono (Int.add_le_add hx.1 (Int.neg_le_neg hy.2))
  have hhi : satSub x y ≤ satSub a.hi b.lo :=
    clampInt64_mono (Int.add_le_add hx.2 (Int.neg_le_neg hy.1))
  exact ⟨⟨hlo, hhi⟩, clampInt64_inInt64 _, Int.le_trans hlo hhi⟩

/-- Soundness of `satMul` 4-corner hull interval rule. -/
theorem satMul_sound (a b : Bound) (x y : Int) (hx : Member x a) (hy : Member y b) :
    Member (satMul x y) (satMulBound a b) ∧ InInt64 (satMul x y) ∧ WellFormed (satMulBound a b) := by
  have hcorners := mul_in_four_corners a b x y hx hy
  have hlo : clampInt64 (min4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi)) ≤ satMul x y :=
    clampInt64_mono hcorners.1
  have hhi : satMul x y ≤ clampInt64 (max4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi)) :=
    clampInt64_mono hcorners.2
  have hminEq : clampInt64 (min4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi)) =
      min4 (satMul a.lo b.lo) (satMul a.lo b.hi) (satMul a.hi b.lo) (satMul a.hi b.hi) := by
    unfold min4 satMul
    rw [clampInt64_min, clampInt64_min, clampInt64_min]
  have hmaxEq : clampInt64 (max4 (a.lo * b.lo) (a.lo * b.hi) (a.hi * b.lo) (a.hi * b.hi)) =
      max4 (satMul a.lo b.lo) (satMul a.lo b.hi) (satMul a.hi b.lo) (satMul a.hi b.hi) := by
    unfold max4 satMul
    rw [clampInt64_max, clampInt64_max, clampInt64_max]
  rw [hminEq] at hlo
  rw [hmaxEq] at hhi
  exact ⟨⟨hlo, hhi⟩, clampInt64_inInt64 _, Int.le_trans hlo hhi⟩

/-- Soundness of `min` when both intervals are known. -/
theorem min_sound (a b : Bound) (x y : Int) (hx : Member x a) (hy : Member y b) :
    Member (min x y) (minBound a b) ∧ WellFormed (minBound a b) := by
  have hlo : min a.lo b.lo ≤ min x y :=
    Int.le_min.mpr ⟨Int.le_trans (Int.min_le_left _ _) hx.1, Int.le_trans (Int.min_le_right _ _) hy.1⟩
  have hhi : min x y ≤ min a.hi b.hi :=
    Int.le_min.mpr ⟨Int.le_trans (Int.min_le_left _ _) hx.2, Int.le_trans (Int.min_le_right _ _) hy.2⟩
  exact ⟨⟨hlo, hhi⟩, Int.le_trans hlo hhi⟩

/-- Soundness of `max` when both intervals are known. -/
theorem max_sound (a b : Bound) (x y : Int) (hx : Member x a) (hy : Member y b) :
    Member (max x y) (maxBound a b) ∧ WellFormed (maxBound a b) := by
  have hlo : max a.lo b.lo ≤ max x y :=
    Int.max_le.mpr ⟨Int.le_trans hx.1 (Int.le_max_left _ _), Int.le_trans hy.1 (Int.le_max_right _ _)⟩
  have hhi : max x y ≤ max a.hi b.hi :=
    Int.max_le.mpr ⟨Int.le_trans hx.2 (Int.le_max_left _ _), Int.le_trans hy.2 (Int.le_max_right _ _)⟩
  exact ⟨⟨hlo, hhi⟩, Int.le_trans hlo hhi⟩

/-- Soundness of one-sided `min` when the peer is any `Int64` (even unknown). -/
theorem min_unknown_sound (a : Bound) (x y : Int)
    (hx : Member x a) (hx64 : InInt64 x) (hy64 : InInt64 y) :
    Member (min x y) (minUnknownBound a) ∧ WellFormed (minUnknownBound a) := by
  have hlo : int64Min ≤ min x y := Int.le_min.mpr ⟨hx64.1, hy64.1⟩
  have hhi : min x y ≤ a.hi := Int.le_trans (Int.min_le_left _ _) hx.2
  exact ⟨⟨hlo, hhi⟩, Int.le_trans hlo hhi⟩

/-- Soundness of one-sided `max` when the peer is any `Int64` (even unknown). -/
theorem max_unknown_sound (a : Bound) (x y : Int)
    (hx : Member x a) (hx64 : InInt64 x) (hy64 : InInt64 y) :
    Member (max x y) (maxUnknownBound a) ∧ WellFormed (maxUnknownBound a) := by
  have hlo : a.lo ≤ max x y := Int.le_trans hx.1 (Int.le_max_left _ _)
  have hhi : max x y ≤ int64Max := Int.max_le.mpr ⟨hx64.2, hy64.2⟩
  exact ⟨⟨hlo, hhi⟩, Int.le_trans hlo hhi⟩

/-- Clamping an arbitrary unknown `Int64` with `min (max lo x) hi` always lands in `[lo, hi]`. -/
theorem clamp_unknown_sound (x lo hi : Int)
    (hx : InInt64 x) (hlo : InInt64 lo) (hhi : InInt64 hi) (hord : lo ≤ hi) :
    Member (min (max lo x) hi) ⟨lo, hi⟩ := by
  have h1 := max_unknown_sound (literal lo) lo x (literal_sound lo).1 hlo hx
  have h2 := min_sound (maxUnknownBound (literal lo)) (literal hi) (max lo x) hi h1.1 (literal_sound hi).1
  have hloEq : min lo hi = lo := Int.le_antisymm (Int.min_le_left _ _) (Int.le_min.mpr ⟨Int.le_refl _, hord⟩)
  have hhiEq : min int64Max hi = hi := Int.le_antisymm (Int.min_le_right _ _) (Int.le_min.mpr ⟨hhi.2, Int.le_refl _⟩)
  have hm := h2.1
  unfold minBound maxUnknownBound literal at hm
  rw [hloEq, hhiEq] at hm
  exact hm

/-- Soundness of `length` and `listLength` non-negative interval `[0, INT64_MAX]`. -/
theorem length_sound (n : Int) (hnn : 0 ≤ n) (hmax : n ≤ int64Max) :
    Member n lengthBound ∧ WellFormed lengthBound :=
  ⟨⟨hnn, hmax⟩, by unfold WellFormed lengthBound int64Max; decide⟩

private theorem int_ofNat_le_negSucc_absurd {p q : Nat} (h : Int.ofNat p ≤ Int.negSucc q) : False :=
  Int.not_le.mpr (Int.lt_of_lt_of_le (Int.negSucc_lt_zero q) (Int.natCast_nonneg p)) h

private theorem int_negSucc_le_negSucc {p q : Nat} (h : Int.negSucc p ≤ Int.negSucc q) : q ≤ p :=
  Nat.le_of_succ_le_succ (Int.ofNat_le.mp (Int.neg_le_neg h))

private theorem tdiv_mono_left {a b d : Int} (hab : a ≤ b) (hd : 0 < d) :
    Int.tdiv a d ≤ Int.tdiv b d := by
  cases d with
  | negSucc _ => contradiction
  | ofNat k =>
    cases k with
    | zero => contradiction
    | succ m =>
      cases a with
      | ofNat p =>
        cases b with
        | negSucc q => exact absurd hab int_ofNat_le_negSucc_absurd
        | ofNat q =>
          have hpq : p ≤ q := Int.ofNat_le.mp hab
          simp only [Int.tdiv]
          exact Int.ofNat_le.mpr (Nat.div_le_div_right hpq)
      | negSucc p =>
        cases b with
        | ofNat q =>
          simp only [Int.tdiv]
          have h1 : -(Int.ofNat ((p + 1) / (m + 1))) ≤ 0 := Int.neg_nonpos_of_nonneg (Int.natCast_nonneg _)
          exact Int.le_trans h1 (Int.natCast_nonneg _)
        | negSucc q =>
          have hqp : q ≤ p := int_negSucc_le_negSucc hab
          simp only [Int.tdiv]
          exact Int.neg_le_neg (Int.ofNat_le.mpr (Nat.div_le_div_right (Nat.succ_le_succ hqp)))

private theorem tdiv_anti_right_nonneg {x d1 d2 : Int} (hx : 0 ≤ x) (hd1 : 0 < d1) (hd : d1 ≤ d2) :
    Int.tdiv x d2 ≤ Int.tdiv x d1 := by
  cases x with
  | negSucc _ => contradiction
  | ofNat p =>
    cases d1 with
    | negSucc _ => contradiction
    | ofNat k1 =>
      cases d2 with
      | negSucc _ => exact absurd hd int_ofNat_le_negSucc_absurd
      | ofNat k2 =>
        have hk1 : 0 < k1 := Int.ofNat_lt.mp hd1
        have hk12 : k1 ≤ k2 := Int.ofNat_le.mp hd
        simp only [Int.tdiv]
        exact Int.ofNat_le.mpr (Nat.div_le_div_left hk12 hk1)

private theorem tdiv_mono_right_nonpos {x d1 d2 : Int} (hx : x ≤ 0) (hd1 : 0 < d1) (hd : d1 ≤ d2) :
    Int.tdiv x d1 ≤ Int.tdiv x d2 := by
  cases x with
  | ofNat p =>
    have hp : p = 0 := Int.ofNat_eq_zero.mp (Int.le_antisymm hx (Int.natCast_nonneg p))
    subst hp
    cases d1 with
    | negSucc _ => contradiction
    | ofNat k1 =>
      cases d2 with
      | negSucc _ => exact absurd hd int_ofNat_le_negSucc_absurd
      | ofNat k2 =>
        simp [Int.tdiv]
  | negSucc p =>
    cases d1 with
    | negSucc _ => contradiction
    | ofNat k1 =>
      cases d2 with
      | negSucc _ => exact absurd hd int_ofNat_le_negSucc_absurd
      | ofNat k2 =>
        have hk1 : 0 < k1 := Int.ofNat_lt.mp hd1
        have hk12 : k1 ≤ k2 := Int.ofNat_le.mp hd
        simp only [Int.tdiv]
        exact Int.neg_le_neg (Int.ofNat_le.mpr (Nat.div_le_div_left hk12 hk1))

/-- Soundness of `intDiv` for ANY signed dividend interval `a` and positive divisor interval `b` (`b.lo ≥ 1`),
    proving both interval containment and freedom from `DivideByZero` / `INT64_MIN / -1` overflow. -/
theorem intDiv_sound (a b out : Bound) (x y : Int)
    (hx : Member x a) (hy : Member y b)
    (hdiv : intDivBound a b = .known out) :
    y ≠ 0 ∧ y ≠ -1 ∧ Member (Int.tdiv x y) out ∧ WellFormed out := by
  unfold intDivBound at hdiv
  split at hdiv
  · rename_i hcond
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hcond
    injection hdiv with hout
    subst hout
    have hblo : 0 < b.lo := Int.lt_of_lt_of_le (by decide : (0 : Int) < 1) hcond.1
    have hypos : 0 < y := Int.lt_of_lt_of_le hblo hy.1
    have hynz : y ≠ 0 := Int.ne_of_gt hypos
    have hyn1 : y ≠ -1 := Int.ne_of_gt (Int.lt_trans (by decide : (-1 : Int) < 0) hypos)
    have hlow : min (Int.tdiv a.lo b.lo) (Int.tdiv a.lo b.hi) ≤ Int.tdiv x y := by
      have h1 : Int.tdiv a.lo y ≤ Int.tdiv x y := tdiv_mono_left hx.1 hypos
      by_cases hneg : a.lo ≤ 0
      · have h2 : Int.tdiv a.lo b.lo ≤ Int.tdiv a.lo y := tdiv_mono_right_nonpos hneg hblo hy.1
        exact Int.le_trans (Int.min_le_left _ _) (Int.le_trans h2 h1)
      · have hpos : 0 ≤ a.lo := Int.le_of_lt (Int.lt_of_not_ge hneg)
        have h2 : Int.tdiv a.lo b.hi ≤ Int.tdiv a.lo y := tdiv_anti_right_nonneg hpos hypos hy.2
        exact Int.le_trans (Int.min_le_right _ _) (Int.le_trans h2 h1)
    have hhigh : Int.tdiv x y ≤ max (Int.tdiv a.hi b.lo) (Int.tdiv a.hi b.hi) := by
      have h1 : Int.tdiv x y ≤ Int.tdiv a.hi y := tdiv_mono_left hx.2 hypos
      by_cases hneg : a.hi ≤ 0
      · have h2 : Int.tdiv a.hi y ≤ Int.tdiv a.hi b.hi := tdiv_mono_right_nonpos hneg hypos hy.2
        exact Int.le_trans h1 (Int.le_trans h2 (Int.le_max_right _ _))
      · have hpos : 0 ≤ a.hi := Int.le_of_lt (Int.lt_of_not_ge hneg)
        have h2 : Int.tdiv a.hi y ≤ Int.tdiv a.hi b.lo := tdiv_anti_right_nonneg hpos hblo hy.1
        exact Int.le_trans h1 (Int.le_trans h2 (Int.le_max_left _ _))
    exact ⟨hynz, hyn1, ⟨hlow, hhigh⟩, Int.le_trans hlow hhigh⟩
  · cases hdiv

/-- Bit-by-bit `k`-bit unsigned bitwise AND (pure structural recursion, zero well-founded
    machinery or `Quot.sound`, so Osprey's proof kernel checks it directly). -/
def bitAndN : Nat → Nat → Nat → Nat
  | 0, _, _ => 0
  | k + 1, a, b =>
      (if decide (a % 2 = 1) && decide (b % 2 = 1) then 1 else 0) + 2 * bitAndN k (a / 2) (b / 2)

private theorem bitAndN_le_right : ∀ k a b : Nat, bitAndN k a b ≤ b
  | 0, _, _ => Nat.zero_le _
  | k + 1, a, b => by
      unfold bitAndN
      have ih : bitAndN k (a / 2) (b / 2) ≤ b / 2 := bitAndN_le_right k (a / 2) (b / 2)
      have hdiv : b % 2 + 2 * (b / 2) = b := by
        rw [Nat.add_comm]
        exact Nat.div_add_mod b 2
      have hmul : 2 * bitAndN k (a / 2) (b / 2) ≤ 2 * (b / 2) := Nat.mul_le_mul_left 2 ih
      by_cases hb : b % 2 = 1
      · have hbit : (if decide (a % 2 = 1) && decide (b % 2 = 1) then 1 else 0) ≤ b % 2 := by
          rw [hb]
          cases decide (a % 2 = 1) <;> decide
        exact Nat.le_trans (Nat.add_le_add hbit hmul) (Nat.le_of_eq hdiv)
      · have hdec : decide (b % 2 = 1) = false := decide_eq_false hb
        have hbit : (if decide (a % 2 = 1) && decide (b % 2 = 1) then 1 else 0) = 0 := by
          rw [hdec, Bool.and_false]; rfl
        rw [hbit, Nat.zero_add]
        exact Nat.le_trans hmul (Nat.le_trans (Nat.le_add_left _ (b % 2)) (Nat.le_of_eq hdiv))

private theorem bitAndN_comm : ∀ k a b : Nat, bitAndN k a b = bitAndN k b a
  | 0, _, _ => rfl
  | k + 1, a, b => by
      unfold bitAndN
      rw [Bool.and_comm, bitAndN_comm k (a / 2) (b / 2)]

/-- Two's-complement 64-bit unsigned representation of an `Int64` value:
    non-negative values map to `x.toNat`; negative values shift by `2^64 = 2*int64Max + 2`. -/
def toUInt64Nat (x : Int) : Nat :=
  if 0 ≤ x then x.toNat else (x + int64Max + int64Max + 2).toNat

/-- Two's-complement 64-bit signed interpretation of an unsigned 64-bit `Nat`. -/
def fromUInt64Nat (n : Nat) : Int :=
  if Int.ofNat n ≤ int64Max then Int.ofNat n else Int.ofNat n - int64Max - int64Max - 2

/-- Exact `w`-bit two's-complement bitwise AND (instantiated at `w = 64` for LLVM `and i64`). -/
def bitAndW (w : Nat) (x y : Int) : Int :=
  fromUInt64Nat (bitAndN w (toUInt64Nat x) (toUInt64Nat y))

/-- Exact 64-bit two's-complement bitwise AND matching LLVM `and i64`. -/
def bitAnd64 (x y : Int) : Int := bitAndW 64 x y

private theorem bitAndW_nonneg_right (w : Nat) (x y : Int) (h0 : 0 ≤ y) (hmax : y ≤ int64Max) :
    0 ≤ bitAndW w x y ∧ bitAndW w x y ≤ y := by
  have hyto : toUInt64Nat y = y.toNat := by
    unfold toUInt64Nat
    rw [if_pos h0]
  have hyEq : Int.ofNat y.toNat = y := Int.toNat_of_nonneg h0
  have hle : bitAndN w (toUInt64Nat x) (toUInt64Nat y) ≤ y.toNat := by
    rw [hyto]
    exact bitAndN_le_right w (toUInt64Nat x) y.toNat
  have hleInt : Int.ofNat (bitAndN w (toUInt64Nat x) (toUInt64Nat y)) ≤ y := by
    have h1 := Int.ofNat_le.mpr hle
    exact Int.le_trans h1 (Int.le_of_eq hyEq)
  have hleMax : Int.ofNat (bitAndN w (toUInt64Nat x) (toUInt64Nat y)) ≤ int64Max :=
    Int.le_trans hleInt hmax
  have hval : bitAndW w x y = Int.ofNat (bitAndN w (toUInt64Nat x) (toUInt64Nat y)) := by
    unfold bitAndW fromUInt64Nat
    rw [if_pos hleMax]
  rw [hval]
  exact ⟨Int.natCast_nonneg _, hleInt⟩

private theorem bitAndW_comm (w : Nat) (x y : Int) : bitAndW w x y = bitAndW w y x := by
  unfold bitAndW
  rw [bitAndN_comm]

/-- Soundness of one-sided `bitAnd` when one operand is non-negative (`[0, k.hi]`),
    for EVERY bit-width `w` (including `w = 64` = `bitAnd64`) and EVERY pair of 64-bit
    signed integers (including negative or unknown peer). -/
theorem bitAnd_one_sound (w : Nat) (k out : Bound) (x y : Int)
    (hy : Member y k) (hy64 : InInt64 y) (hbound : bitAndOneBound k = .known out) :
    Member (bitAndW w x y) out ∧ WellFormed out := by
  unfold bitAndOneBound at hbound
  split at hbound
  · rename_i hnn
    simp only [decide_eq_true_eq] at hnn
    injection hbound with hout
    subst hout
    have hyn : 0 ≤ y := Int.le_trans hnn hy.1
    have hland := bitAndW_nonneg_right w x y hyn hy64.2
    have hhi : bitAndW w x y ≤ k.hi := Int.le_trans hland.2 hy.2
    exact ⟨⟨hland.1, hhi⟩, Int.le_trans hland.1 hhi⟩
  · cases hbound

/-- Soundness of two-sided `bitAnd` when both operands are non-negative (`[0, min a.hi b.hi]`),
    for EVERY bit-width `w` (including `w = 64` = `bitAnd64`). -/
theorem bitAnd_both_sound (w : Nat) (a b out : Bound) (x y : Int)
    (hx : Member x a) (hy : Member y b) (hx64 : InInt64 x) (hy64 : InInt64 y)
    (hbound : bitAndBothBound a b = .known out) :
    Member (bitAndW w x y) out ∧ WellFormed out := by
  unfold bitAndBothBound at hbound
  split at hbound
  · rename_i hnn
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hnn
    injection hbound with hout
    subst hout
    have hxn : 0 ≤ x := Int.le_trans hnn.1 hx.1
    have hyn : 0 ≤ y := Int.le_trans hnn.2 hy.1
    have hr := bitAndW_nonneg_right w x y hyn hy64.2
    have hl := bitAndW_nonneg_right w y x hxn hx64.2
    rw [bitAndW_comm] at hl
    have hhi : bitAndW w x y ≤ min a.hi b.hi :=
      Int.le_min.mpr ⟨Int.le_trans hl.2 hx.2, Int.le_trans hr.2 hy.2⟩
    exact ⟨⟨hr.1, hhi⟩, Int.le_trans hr.1 hhi⟩
  · cases hbound

private theorem fdiv_nonneg_eq_nat (x : Int) (d : Nat) (hx : 0 ≤ x) :
    Int.fdiv x (Int.ofNat d) = Int.ofNat (x.toNat / d) := by
  cases x with
  | negSucc _ => contradiction
  | ofNat n =>
    cases n with
    | zero => simp [Int.fdiv]
    | succ k => simp [Int.fdiv]

private theorem toNat_le_toNat_of_le {u v : Int} (hu : 0 ≤ u) (huv : u ≤ v) : u.toNat ≤ v.toNat := by
  cases u with
  | negSucc _ => contradiction
  | ofNat a =>
    cases v with
    | negSucc _ => exact absurd huv int_ofNat_le_negSucc_absurd
    | ofNat b => exact Int.ofNat_le.mp huv

/-- Soundness of tight `shiftRight` rule when `a.lo ≥ 0` and `0 ≤ b.lo ≤ b.hi ≤ 63`. -/
theorem shiftRight_tight_sound (a b out : Bound) (x y : Int)
    (hx : Member x a) (hy : Member y b)
    (hbound : shiftRightTightBound a b = .known out) :
    Member (totalShiftRight x y) out ∧ WellFormed out := by
  unfold shiftRightTightBound at hbound
  split at hbound
  · rename_i hcond
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hcond
    rcases hcond with ⟨⟨⟨ha0, hb0⟩, hblo⟩, hb63⟩
    injection hbound with hout
    subst hout
    rcases hx with ⟨hxlo, hxhi⟩
    rcases hy with ⟨hylo, hyhi⟩
    have hyn : 0 ≤ y := Int.le_trans hb0 hylo
    have hy64 : y < 64 := Int.lt_of_le_of_lt (Int.le_trans hyhi hb63) (by decide : (63 : Int) < 64)
    have hxn : 0 ≤ x := Int.le_trans ha0 hxlo
    have hahi : 0 ≤ a.hi := Int.le_trans hxn hxhi
    have hshift : totalShiftRight x y = Int.fdiv x (Int.ofNat (2 ^ y.toNat)) := by
      unfold totalShiftRight
      simp [hyn, hy64]
    rw [hshift, fdiv_nonneg_eq_nat x _ hxn, fdiv_nonneg_eq_nat a.lo _ ha0, fdiv_nonneg_eq_nat a.hi _ hahi]
    have hpow_pos : ∀ k : Nat, 0 < 2 ^ k := fun k => Nat.pow_pos (by decide)
    have hy_le_hi : y.toNat ≤ b.hi.toNat := toNat_le_toNat_of_le hyn hyhi
    have hlo_le_y : b.lo.toNat ≤ y.toNat := toNat_le_toNat_of_le hb0 hylo
    have hpow1 : 2 ^ y.toNat ≤ 2 ^ b.hi.toNat := Nat.pow_le_pow_right (by decide) hy_le_hi
    have hpow2 : 2 ^ b.lo.toNat ≤ 2 ^ y.toNat := Nat.pow_le_pow_right (by decide) hlo_le_y
    have halo_le_x : a.lo.toNat ≤ x.toNat := toNat_le_toNat_of_le ha0 hxlo
    have hx_le_ahi : x.toNat ≤ a.hi.toNat := toNat_le_toNat_of_le hxn hxhi
    have hlow : a.lo.toNat / 2 ^ b.hi.toNat ≤ x.toNat / 2 ^ y.toNat :=
      Nat.le_trans (Nat.div_le_div_left hpow1 (hpow_pos _)) (Nat.div_le_div_right halo_le_x)
    have hhigh : x.toNat / 2 ^ y.toNat ≤ a.hi.toNat / 2 ^ b.lo.toNat :=
      Nat.le_trans (Nat.div_le_div_right hx_le_ahi) (Nat.div_le_div_left hpow2 (hpow_pos _))
    exact ⟨⟨Int.ofNat_le.mpr hlow, Int.ofNat_le.mpr hhigh⟩, Int.ofNat_le.mpr (Nat.le_trans hlow hhigh)⟩
  · cases hbound

/-- Soundness of total `shiftRight` rule when `a.lo ≥ 0` for ANY shift count `y`
    (negative, ≥ 64, or unknown): Osprey's `total_shift` guarantees `[0, a.hi]`. -/
theorem shiftRight_nonneg_sound (a out : Bound) (x y : Int)
    (hx : Member x a) (hbound : shiftRightNonnegBound a = .known out) :
    Member (totalShiftRight x y) out ∧ WellFormed out := by
  unfold shiftRightNonnegBound at hbound
  split at hbound
  · rename_i ha0
    simp only [decide_eq_true_eq] at ha0
    injection hbound with hout
    subst hout
    rcases hx with ⟨hxlo, hxhi⟩
    have hxn : 0 ≤ x := Int.le_trans ha0 hxlo
    have hahi : 0 ≤ a.hi := Int.le_trans hxn hxhi
    unfold totalShiftRight
    split
    · rw [fdiv_nonneg_eq_nat x _ hxn]
      have hdiv_le : x.toNat / 2 ^ y.toNat ≤ x.toNat := Nat.div_le_self _ _
      have htoNat : Int.ofNat x.toNat = x := Int.toNat_of_nonneg hxn
      have hhi : Int.ofNat (x.toNat / 2 ^ y.toNat) ≤ a.hi :=
        Int.le_trans (Int.ofNat_le.mpr hdiv_le) (htoNat ▸ hxhi)
      exact ⟨⟨Int.natCast_nonneg _, hhi⟩, hahi⟩
    · have hnotlt : ¬ x < 0 := Int.not_lt.mpr hxn
      simp [hnotlt]
      exact ⟨⟨Int.le_refl 0, hahi⟩, hahi⟩
  · cases hbound

/-- Soundness of `%` (`Int.tmod`) for non-negative dividend and positive divisor (`[0, min a.hi (b.hi - 1)]`). -/
theorem rem_nonneg_sound (a b out : Bound) (x y : Int)
    (hx : Member x a) (hy : Member y b)
    (hbound : remNonnegBound a b = .known out) :
    y ≠ 0 ∧ Member (Int.tmod x y) out ∧ WellFormed out := by
  unfold remNonnegBound at hbound
  split at hbound
  · rename_i hcond
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hcond
    rcases hcond with ⟨⟨ha0, hb1⟩, _⟩
    injection hbound with hout
    subst hout
    rcases hx with ⟨hxlo, hxhi⟩
    rcases hy with ⟨hylo, hyhi⟩
    have hxn : 0 ≤ x := Int.le_trans ha0 hxlo
    have hypos : 0 < y := Int.lt_of_lt_of_le (by decide : (0 : Int) < 1) (Int.le_trans hb1 hylo)
    have hynz : y ≠ 0 := Int.ne_of_gt hypos
    cases x with
    | negSucc _ => contradiction
    | ofNat p =>
      cases y with
      | negSucc _ => contradiction
      | ofNat q =>
        have hqpos : 0 < q := Int.ofNat_lt.mp hypos
        simp only [Int.tmod]
        have h1 : p % q ≤ p := Nat.mod_le p q
        have h2 : p % q < q := Nat.mod_lt p hqpos
        have hhi1 : Int.ofNat (p % q) ≤ a.hi := Int.le_trans (Int.ofNat_le.mpr h1) hxhi
        have hlt_bhi : Int.ofNat (p % q) < b.hi := Int.lt_of_lt_of_le (Int.ofNat_lt.mpr h2) hyhi
        have hhi2 : Int.ofNat (p % q) ≤ b.hi - 1 := Int.le_sub_one_of_lt hlt_bhi
        have hhi : Int.ofNat (p % q) ≤ min a.hi (b.hi - 1) := Int.le_min.mpr ⟨hhi1, hhi2⟩
        exact ⟨hynz, ⟨Int.natCast_nonneg _, hhi⟩, Int.le_trans (Int.natCast_nonneg _) hhi⟩
  · cases hbound

/-- Soundness of interval hull (`joinBound`) for merging `match`/`if` branches. -/
theorem join_sound (a b : Bound) (x : Int) (hx : Member x a ∨ Member x b) :
    Member x (joinBound a b) ∧ WellFormed (joinBound a b) := by
  unfold joinBound Member WellFormed at *
  rcases hx with ⟨hlo, hhi⟩ | ⟨hlo, hhi⟩
  · have h1 := Int.le_trans (Int.min_le_left a.lo b.lo) hlo
    have h2 := Int.le_trans hhi (Int.le_max_left a.hi b.hi)
    exact ⟨⟨h1, h2⟩, Int.le_trans h1 h2⟩
  · have h1 := Int.le_trans (Int.min_le_right a.lo b.lo) hlo
    have h2 := Int.le_trans hhi (Int.le_max_right a.hi b.hi)
    exact ⟨⟨h1, h2⟩, Int.le_trans h1 h2⟩

/-- Soundness of interval intersection (`intersectBound`) for branch narrowing. -/
theorem intersect_sound (a b out : Bound) (x : Int)
    (hxa : Member x a) (hxb : Member x b) (hint : intersectBound a b = .known out) :
    Member x out ∧ WellFormed out := by
  unfold intersectBound at hint
  split at hint
  · rename_i hle
    simp only [decide_eq_true_eq] at hle
    injection hint with hout
    subst hout
    exact ⟨⟨Int.max_le.mpr ⟨hxa.1, hxb.1⟩, Int.le_min.mpr ⟨hxa.2, hxb.2⟩⟩, hle⟩
  · cases hint

end BoundedIntervals
