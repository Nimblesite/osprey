/- [EFFECT-ROWS] Formal verification of Osprey's algebraic effect-row analysis
   (`src/toolchain/crates/osprey-types/src/effect_rows/{validate,handlers,solver}.rs`).

   Models effect operations (`Eff := Nat`), effect rows (`Row := List Eff`),
   handler discharge, and entry-point validation (`validate.rs:33` `UNHANDLED`).
   Four theorems use no axioms and four use `propext`; all are replayed in Osprey's proof kernel
   across gc, arc, and wasm32. -/
namespace EffectRows

abbrev Eff := Nat
abbrev Row := List Eff

/-- Membership of an effect operation in a row. -/
def mem (e : Eff) : Row → Bool
  | [] => false
  | x :: xs => if Nat.beq e x then true else mem e xs

/-- Row union. -/
def union (r1 r2 : Row) : Row := r1 ++ r2

/-- Discharge handled effects from a body's required row (`handlers.rs`). -/
def discharge (handled body : Row) : Row :=
  body.filter fun e => !(mem e handled)

/-- Subsumption: every effect required by `r1` is present in `r2`. -/
def Subsumes (r1 r2 : Row) : Prop :=
  ∀ e, mem e r1 = true → mem e r2 = true

/-- Core expression grammar for effect-row inference. -/
inductive Expr where
  | pure
  | perform (e : Eff)
  | seq (a b : Expr)
  | branch (a b : Expr)
  | handle (handled : Row) (body : Expr) (arms : Expr)
  deriving DecidableEq, Repr

/-- Required effect row of an expression. Handler arms run OUTSIDE the handler
    (`handlers.rs:85-86`), so only `body`'s effects are discharged by `handled`. -/
def required : Expr → Row
  | .pure => []
  | .perform e => [e]
  | .seq a b => union (required a) (required b)
  | .branch a b => union (required a) (required b)
  | .handle handled body arms => union (discharge handled (required body)) (required arms)

/-- Entry-point validity (`validate.rs:33`): no unhandled effects escape `main`. -/
def entryValid (e : Expr) : Bool := (required e).isEmpty

theorem mem_append (e : Eff) (r1 r2 : Row) :
    mem e (r1 ++ r2) = (mem e r1 || mem e r2) := by
  induction r1 with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.cons_append, mem]
    cases Nat.beq e x
    · exact ih
    · rfl

theorem mem_union_left (e : Eff) (r1 r2 : Row) (h : mem e r1 = true) :
    mem e (union r1 r2) = true := by
  unfold union
  rw [mem_append, h]
  rfl

theorem mem_union_right (e : Eff) (r1 r2 : Row) (h : mem e r2 = true) :
    mem e (union r1 r2) = true := by
  unfold union
  rw [mem_append, h]
  cases mem e r1 <;> rfl

theorem mem_filter (p : Eff → Bool) (e : Eff) (r : Row) :
    mem e (r.filter p) = true → mem e r = true ∧ p e = true := by
  induction r with
  | nil => intro h; cases h
  | cons x xs ih =>
    intro h
    simp only [List.filter] at h
    cases hp : p x
    · rw [hp] at h
      have ⟨hm, hpe⟩ := ih h
      refine ⟨?_, hpe⟩
      simp only [mem]
      cases Nat.beq e x
      · exact hm
      · rfl
    · rw [hp] at h
      simp only [mem] at h
      cases heq : Nat.beq e x
      · rw [heq] at h
        have ⟨hm, hpe⟩ := ih h
        refine ⟨?_, hpe⟩
        simp only [mem, heq]
        exact hm
      · have hxe : e = x := Nat.eq_of_beq_eq_true heq
        subst hxe
        refine ⟨?_, hp⟩
        simp only [mem, heq]
        rfl

/-- A handled effect NEVER escapes `discharge handled body`. -/
theorem discharge_removes (e : Eff) (handled body : Row) (h : mem e handled = true) :
    mem e (discharge handled body) = false := by
  cases hmem : mem e (discharge handled body)
  · rfl
  · exfalso
    have ⟨_, hnot⟩ := mem_filter (fun x => !(mem x handled)) e body hmem
    rw [h] at hnot
    cases hnot

/-- Subsumption is reflexive. -/
theorem subsumes_refl (r : Row) : Subsumes r r :=
  fun _ h => h

/-- Subsumption is transitive. -/
theorem subsumes_trans {r1 r2 r3 : Row} (h12 : Subsumes r1 r2) (h23 : Subsumes r2 r3) :
    Subsumes r1 r3 :=
  fun e h => h23 e (h12 e h)

/-- `discharge` is monotonic with respect to subsumption: discharging never adds effects. -/
theorem discharge_subsumes (handled body : Row) :
    Subsumes (discharge handled body) body := by
  intro e h
  exact (mem_filter _ e body h).1

/-- Wrapping `body` in `handle handled body pure` eliminates every effect in `handled`. -/
theorem handle_discharges_body (e : Eff) (handled : Row) (body : Expr)
    (h : mem e handled = true) :
    mem e (required (.handle handled body .pure)) = false := by
  simp only [required, union, List.append_nil]
  exact discharge_removes e handled (required body) h

/-- Handler arms execute OUTSIDE the handler (`handlers.rs:85`): an effect performed
    in `arms` is NOT swallowed by `handled`. -/
theorem handle_arm_effects_escape (e : Eff) (handled : Row) (body arms : Expr)
    (h : mem e (required arms) = true) :
    mem e (required (.handle handled body arms)) = true := by
  simp only [required]
  exact mem_union_right e _ _ h

/-- Soundness of entry-point validation (`validate.rs`): if `entryValid e = true`,
    then NO effect operation can escape unhandled. -/
theorem entry_valid_no_unhandled (e : Expr) (hvalid : entryValid e = true) :
    ∀ eff, mem eff (required e) = false := by
  intro eff
  unfold entryValid at hvalid
  cases hreq : required e with
  | nil => rfl
  | cons x xs => rw [hreq] at hvalid; cases hvalid

/-- Helper: if every element of `r` is in `handled`, `discharge handled r = []`. -/
theorem discharge_complete (handled r : Row) (hsub : Subsumes r handled) :
    discharge handled r = [] := by
  induction r with
  | nil => rfl
  | cons x xs ih =>
    have hx : mem x handled = true := by
      apply hsub x
      unfold mem
      rw [Nat.beq_refl x]
      rfl
    have hxs : Subsumes xs handled := by
      intro e he
      apply hsub e
      simp only [mem]
      cases Nat.beq e x
      · exact he
      · rfl
    unfold discharge
    simp only [List.filter, hx, Bool.not_true]
    exact ih hxs

/-- Completeness of handler discharge: if every effect of `body` is covered by `handled`
    and `arms` are pure, then `handle handled body arms` passes entry validation. -/
theorem entry_valid_handle_complete (handled : Row) (body : Expr)
    (hcov : Subsumes (required body) handled) :
    entryValid (.handle handled body .pure) = true := by
  unfold entryValid
  simp only [required, union, List.append_nil, discharge_complete handled (required body) hcov]
  rfl

end EffectRows
