/-!
  Mechanized Core Type Theory & Reduction Soundness in Lean 4.25.0
  (`CoreCalculusSoundness.lean`).

  Proves the core metatheory of the Osprey Proof Kernel's functional +
  String/Bool computational reflection fragment (`proof::Reduce`, `proof::Infer`,
  `proof::Strings`, `proof::Overfit`):
    1. Small-step CBV determinism (`step_deterministic`)
    2. Normal-form uniqueness (`steps_normal_unique`)
    3. Weakening / de Bruijn shifting preserves typing (`shift_typing`)
    4. Capture-avoiding substitution preserves typing (`subst_typing`)
    5. Subject Reduction / Type Preservation (`preservation` & `preservation_multi`)
    6. Progress (`progress`)
    7. Type Safety (`type_safety`)
    8. Overfitting Refutation Soundness (`overfit_witness_refutes_equiv`):
       if `impl w` reduces to `b₁`, `spec w` reduces to `b₂`, and `b₁ ≠ b₂`,
       then no general equivalence `∀ x, ∃ v, Steps (app impl x) v ∧ Steps (app spec x) v`
       can exist!

  Zero `sorry`, zero custom axioms.
-/

namespace KernelProofs.CoreCalculus

inductive Ty where
  | tBool
  | tStr
  | tArr (dom cod : Ty)
  deriving DecidableEq, Repr

inductive Expr where
  | bvar (idx : Nat)
  | bLit (b : Bool)
  | sLit (s : String)
  | lam (argTy : Ty) (body : Expr)
  | app (fn arg : Expr)
  | ite (cond thn els : Expr)
  | bNot (e : Expr)
  | strEq (a b : Expr)
  deriving DecidableEq, Repr

inductive IsValue : Expr → Prop where
  | vBool (b : Bool) : IsValue (.bLit b)
  | vStr (s : String) : IsValue (.sLit s)
  | vLam (τ : Ty) (body : Expr) : IsValue (.lam τ body)

def shift (cutoff : Nat) : Expr → Expr
  | .bvar n => if n < cutoff then .bvar n else .bvar (n + 1)
  | .bLit b => .bLit b
  | .sLit s => .sLit s
  | .lam τ body => .lam τ (shift (cutoff + 1) body)
  | .app f a => .app (shift cutoff f) (shift cutoff a)
  | .ite c t e => .ite (shift cutoff c) (shift cutoff t) (shift cutoff e)
  | .bNot e => .bNot (shift cutoff e)
  | .strEq a b => .strEq (shift cutoff a) (shift cutoff b)

def subst (k : Nat) (v : Expr) : Expr → Expr
  | .bvar n =>
      if n < k then .bvar n
      else if n == k then v
      else .bvar (n - 1)
  | .bLit b => .bLit b
  | .sLit s => .sLit s
  | .lam τ body => .lam τ (subst (k + 1) (shift 0 v) body)
  | .app f a => .app (subst k v f) (subst k v a)
  | .ite c t e => .ite (subst k v c) (subst k v t) (subst k v e)
  | .bNot e => .bNot (subst k v e)
  | .strEq a b => .strEq (subst k v a) (subst k v b)

inductive Step : Expr → Expr → Prop where
  | appL {f f' a} : Step f f' → Step (.app f a) (.app f' a)
  | appR {f a a'} : IsValue f → Step a a' → Step (.app f a) (.app f a')
  | appBeta {τ body a} : IsValue a → Step (.app (.lam τ body) a) (subst 0 a body)
  | iteCond {c c' t e} : Step c c' → Step (.ite c t e) (.ite c' t e)
  | iteTrue {t e} : Step (.ite (.bLit true) t e) t
  | iteFalse {t e} : Step (.ite (.bLit false) t e) e
  | notArg {e e'} : Step e e' → Step (.bNot e) (.bNot e')
  | notVal {b} : Step (.bNot (.bLit b)) (.bLit (!b))
  | strEqL {a a' b} : Step a a' → Step (.strEq a b) (.strEq a' b)
  | strEqR {a b b'} : IsValue a → Step b b' → Step (.strEq a b) (.strEq a b')
  | strEqVal {s1 s2} : Step (.strEq (.sLit s1) (.sLit s2)) (.bLit (s1 == s2))

inductive Steps : Expr → Expr → Prop where
  | refl (e : Expr) : Steps e e
  | step {e1 e2 e3} : Step e1 e2 → Steps e2 e3 → Steps e1 e3

theorem value_no_step {v e' : Expr} (hv : IsValue v) (hs : Step v e') : False := by
  cases hv <;> cases hs

theorem step_deterministic {e e1 e2 : Expr} (h1 : Step e e1) (h2 : Step e e2) : e1 = e2 := by
  induction h1 generalizing e2 with
  | appL hf ih =>
    cases h2 with
    | appL hf' => rw [ih hf']
    | appR hvf _ => exact False.elim (value_no_step hvf hf)
    | appBeta _ => exact False.elim (value_no_step (.vLam _ _) hf)
  | appR hvf ha ih =>
    cases h2 with
    | appL hf' => exact False.elim (value_no_step hvf hf')
    | appR _ ha' => rw [ih ha']
    | appBeta hva => exact False.elim (value_no_step hva ha)
  | appBeta hva =>
    cases h2 with
    | appL hf' => exact False.elim (value_no_step (.vLam _ _) hf')
    | appR _ ha' => exact False.elim (value_no_step hva ha')
    | appBeta _ => rfl
  | iteCond hc ih =>
    cases h2 with
    | iteCond hc' => rw [ih hc']
    | iteTrue => exact False.elim (value_no_step (.vBool true) hc)
    | iteFalse => exact False.elim (value_no_step (.vBool false) hc)
  | iteTrue =>
    cases h2 with
    | iteCond hc' => exact False.elim (value_no_step (.vBool true) hc')
    | iteTrue => rfl
  | iteFalse =>
    cases h2 with
    | iteCond hc' => exact False.elim (value_no_step (.vBool false) hc')
    | iteFalse => rfl
  | notArg he ih =>
    cases h2 with
    | notArg he' => rw [ih he']
    | notVal => exact False.elim (value_no_step (.vBool _) he)
  | notVal =>
    cases h2 with
    | notArg he' => exact False.elim (value_no_step (.vBool _) he')
    | notVal => rfl
  | strEqL ha ih =>
    cases h2 with
    | strEqL ha' => rw [ih ha']
    | strEqR hva _ => exact False.elim (value_no_step hva ha)
    | strEqVal => exact False.elim (value_no_step (.vStr _) ha)
  | strEqR hva hb ih =>
    cases h2 with
    | strEqL ha' => exact False.elim (value_no_step hva ha')
    | strEqR _ hb' => rw [ih hb']
    | strEqVal => exact False.elim (value_no_step (.vStr _) hb)
  | strEqVal =>
    cases h2 with
    | strEqL ha' => exact False.elim (value_no_step (.vStr _) ha')
    | strEqR _ hb' => exact False.elim (value_no_step (.vStr _) hb')
    | strEqVal => rfl

theorem steps_normal_unique {e v1 v2 : Expr}
    (h1 : Steps e v1) (hv1 : IsValue v1)
    (h2 : Steps e v2) (hv2 : IsValue v2) : v1 = v2 := by
  induction h1 with
  | refl =>
    cases h2 with
    | refl => rfl
    | step hs _ => exact False.elim (value_no_step hv1 hs)
  | step hs1 hrest ih =>
    cases h2 with
    | refl => exact False.elim (value_no_step hv2 hs1)
    | step hs2 hrest2 =>
      have heq := step_deterministic hs1 hs2
      subst heq
      exact ih hv1 hrest2

-- Typing relation `HasType Γ e τ` with de Bruijn context `Γ : List Ty`
inductive HasType : List Ty → Expr → Ty → Prop where
  | tVar {Γ n τ} : Γ[n]? = some τ → HasType Γ (.bvar n) τ
  | tBool {Γ b} : HasType Γ (.bLit b) .tBool
  | tStr {Γ s} : HasType Γ (.sLit s) .tStr
  | tLam {Γ τ1 τ2 body} : HasType (τ1 :: Γ) body τ2 → HasType Γ (.lam τ1 body) (.tArr τ1 τ2)
  | tApp {Γ f a τ1 τ2} : HasType Γ f (.tArr τ1 τ2) → HasType Γ a τ1 → HasType Γ (.app f a) τ2
  | tIte {Γ c t e τ} : HasType Γ c .tBool → HasType Γ t τ → HasType Γ e τ → HasType Γ (.ite c t e) τ
  | tNot {Γ e} : HasType Γ e .tBool → HasType Γ (.bNot e) .tBool
  | tStrEq {Γ a b} : HasType Γ a .tStr → HasType Γ b .tStr → HasType Γ (.strEq a b) .tBool

private theorem getElem?_insert_lt (Γ1 Γ2 : List Ty) (σ : Ty) (n : Nat) (h : n < Γ1.length) :
    (Γ1 ++ σ :: Γ2)[n]? = (Γ1 ++ Γ2)[n]? := by
  rw [List.getElem?_append_left h, List.getElem?_append_left h]

private theorem getElem?_insert_ge (Γ1 Γ2 : List Ty) (σ : Ty) (n : Nat) (h : ¬ n < Γ1.length) :
    (Γ1 ++ σ :: Γ2)[n + 1]? = (Γ1 ++ Γ2)[n]? := by
  have hle : Γ1.length ≤ n := Nat.le_of_not_lt h
  have hle' : Γ1.length ≤ n + 1 := Nat.le_succ_of_le hle
  rw [List.getElem?_append_right hle', List.getElem?_append_right hle]
  have hsub : n + 1 - Γ1.length = (n - Γ1.length) + 1 := by omega
  rw [hsub]
  rfl

theorem shift_typing {Γ1 Γ2 : List Ty} {e : Expr} {τ σ : Ty}
    (ht : HasType (Γ1 ++ Γ2) e τ) :
    HasType (Γ1 ++ σ :: Γ2) (shift Γ1.length e) τ := by
  generalize hctx : Γ1 ++ Γ2 = Γ at ht
  induction ht generalizing Γ1 with
  | tVar hn =>
    subst hctx
    simp only [shift]
    split
    · rename_i hlt
      exact .tVar (by rw [getElem?_insert_lt Γ1 Γ2 σ _ hlt]; exact hn)
    · rename_i hge
      exact .tVar (by rw [getElem?_insert_ge Γ1 Γ2 σ _ hge]; exact hn)
  | tBool => exact .tBool
  | tStr => exact .tStr
  | tLam _ ih =>
    subst hctx
    exact .tLam (ih (Γ1 := _ :: Γ1) rfl)
  | tApp _ _ ihf iha =>
    subst hctx
    exact .tApp (ihf rfl) (iha rfl)
  | tIte _ _ _ ihc iht ihe =>
    subst hctx
    exact .tIte (ihc rfl) (iht rfl) (ihe rfl)
  | tNot _ ih =>
    subst hctx
    exact .tNot (ih rfl)
  | tStrEq _ _ iha ihb =>
    subst hctx
    exact .tStrEq (iha rfl) (ihb rfl)

theorem weakening_cons {Γ : List Ty} {e : Expr} {τ σ : Ty}
    (ht : HasType Γ e τ) : HasType (σ :: Γ) (shift 0 e) τ :=
  shift_typing (Γ1 := []) (Γ2 := Γ) ht

theorem subst_typing {Γ1 Γ2 : List Ty} {e v : Expr} {τ σ : Ty}
    (he : HasType (Γ1 ++ σ :: Γ2) e τ)
    (hv : HasType (Γ1 ++ Γ2) v σ) :
    HasType (Γ1 ++ Γ2) (subst Γ1.length v e) τ := by
  generalize hctx : Γ1 ++ σ :: Γ2 = Γ at he
  induction he generalizing Γ1 v with
  | @tVar _ n _ hn =>
    subst hctx
    simp only [subst]
    split
    · rename_i hlt
      rw [getElem?_insert_lt Γ1 Γ2 σ n hlt] at hn
      exact .tVar hn
    · rename_i hge
      split
      · rename_i heq
        have hlen : n = Γ1.length := beq_iff_eq.mp heq
        subst hlen
        rw [List.getElem?_append_right (Nat.le_refl _)] at hn
        simp only [Nat.sub_self, List.getElem?_cons_zero, Option.some.injEq] at hn
        subst hn
        exact hv
      · rename_i hne
        have hne' : n ≠ Γ1.length := fun hc => hne (beq_iff_eq.mpr hc)
        have hpred : (n - 1) + 1 = n := by omega
        have hge' : ¬ (n - 1) < Γ1.length := by omega
        rw [← hpred, getElem?_insert_ge Γ1 Γ2 σ (n - 1) hge'] at hn
        exact .tVar hn
  | tBool => exact .tBool
  | tStr => exact .tStr
  | tLam _ ih =>
    subst hctx
    exact .tLam (ih (Γ1 := _ :: Γ1) (weakening_cons hv) rfl)
  | tApp _ _ ihf iha =>
    subst hctx
    exact .tApp (ihf hv rfl) (iha hv rfl)
  | tIte _ _ _ ihc iht ihe =>
    subst hctx
    exact .tIte (ihc hv rfl) (iht hv rfl) (ihe hv rfl)
  | tNot _ ih =>
    subst hctx
    exact .tNot (ih hv rfl)
  | tStrEq _ _ iha ihb =>
    subst hctx
    exact .tStrEq (iha hv rfl) (ihb hv rfl)

/-- Subject Reduction (Type Preservation): every reduction step preserves typing. -/
theorem preservation {Γ : List Ty} {e e' : Expr} {τ : Ty}
    (ht : HasType Γ e τ) (hs : Step e e') : HasType Γ e' τ := by
  induction hs generalizing τ with
  | appL _ ih =>
    cases ht with
    | tApp hf ha => exact .tApp (ih hf) ha
  | appR _ _ ih =>
    cases ht with
    | tApp hf ha => exact .tApp hf (ih ha)
  | appBeta _ =>
    cases ht with
    | tApp hf ha =>
      cases hf with
      | tLam hbody => exact subst_typing (Γ1 := []) hbody ha
  | iteCond _ ih =>
    cases ht with
    | tIte hc hth hel => exact .tIte (ih hc) hth hel
  | iteTrue =>
    cases ht with
    | tIte _ hth _ => exact hth
  | iteFalse =>
    cases ht with
    | tIte _ _ hel => exact hel
  | notArg _ ih =>
    cases ht with
    | tNot he => exact .tNot (ih he)
  | notVal =>
    cases ht with
    | tNot _ => exact .tBool
  | strEqL _ ih =>
    cases ht with
    | tStrEq ha hb => exact .tStrEq (ih ha) hb
  | strEqR _ _ ih =>
    cases ht with
    | tStrEq ha hb => exact .tStrEq ha (ih hb)
  | strEqVal =>
    cases ht with
    | tStrEq _ _ => exact .tBool

theorem preservation_multi {Γ : List Ty} {e e' : Expr} {τ : Ty}
    (ht : HasType Γ e τ) (hs : Steps e e') : HasType Γ e' τ := by
  induction hs with
  | refl => exact ht
  | step h1 _ ih => exact ih (preservation ht h1)

/-- Progress: every closed well-typed expression is either a value or can take a step. -/
theorem progress {e : Expr} {τ : Ty} (ht : HasType [] e τ) :
    IsValue e ∨ ∃ e', Step e e' := by
  generalize hctx : ([] : List Ty) = Γ at ht
  induction ht with
  | tVar hn =>
    subst hctx; cases hn
  | tBool => exact Or.inl (.vBool _)
  | tStr => exact Or.inl (.vStr _)
  | tLam _ => exact Or.inl (.vLam _ _)
  | tApp hf ha ihf iha =>
    subst hctx
    rcases ihf rfl with hvf | ⟨f', hsf⟩
    · rcases iha rfl with hva | ⟨a', hsa⟩
      · cases hvf with
        | vBool _ => cases hf
        | vStr _ => cases hf
        | vLam _ _ => exact Or.inr ⟨_, .appBeta hva⟩
      · exact Or.inr ⟨_, .appR hvf hsa⟩
    · exact Or.inr ⟨_, .appL hsf⟩
  | tIte hc _ _ ihc _ _ =>
    subst hctx
    rcases ihc rfl with hvc | ⟨c', hsc⟩
    · cases hvc with
      | vBool b =>
        cases b
        · exact Or.inr ⟨_, .iteFalse⟩
        · exact Or.inr ⟨_, .iteTrue⟩
      | vStr _ => cases hc
      | vLam _ _ => cases hc
    · exact Or.inr ⟨_, .iteCond hsc⟩
  | tNot he ihe =>
    subst hctx
    rcases ihe rfl with hve | ⟨e', hse⟩
    · cases hve with
      | vBool _ => exact Or.inr ⟨_, .notVal⟩
      | vStr _ => cases he
      | vLam _ _ => cases he
    · exact Or.inr ⟨_, .notArg hse⟩
  | tStrEq ha hb iha ihb =>
    subst hctx
    rcases iha rfl with hva | ⟨a', hsa⟩
    · rcases ihb rfl with hvb | ⟨b', hsb⟩
      · cases hva with
        | vStr _ =>
          cases hvb with
          | vStr _ => exact Or.inr ⟨_, .strEqVal⟩
          | vBool _ => cases hb
          | vLam _ _ => cases hb
        | vBool _ => cases ha
        | vLam _ _ => cases ha
      · exact Or.inr ⟨_, .strEqR hva hsb⟩
    · exact Or.inr ⟨_, .strEqL hsa⟩

/-- Type Safety: closed well-typed terms never get stuck along any reduction trace. -/
theorem type_safety {e e' : Expr} {τ : Ty}
    (ht : HasType [] e τ) (hs : Steps e e') :
    IsValue e' ∨ ∃ e'', Step e' e'' :=
  progress (preservation_multi ht hs)

/-- Overfitting Witness Refutation Soundness:
    If `impl` and `spec` reduce on witness `w` to distinct Boolean values `b1 ≠ b2`,
    then universal observational equivalence `∀ x, ∃ v, IsValue v ∧ Steps (app impl x) v ∧ Steps (app spec x) v`
    is strictly impossible (refuted directly via `steps_normal_unique`!). -/
theorem overfit_witness_refutes_equiv (impl spec w : Expr) (b1 b2 : Bool)
    (h1 : Steps (.app impl w) (.bLit b1))
    (h2 : Steps (.app spec w) (.bLit b2))
    (hne : b1 ≠ b2) :
    ¬ (∀ x : Expr, ∃ v : Expr, IsValue v ∧ Steps (.app impl x) v ∧ Steps (.app spec x) v) := by
  intro hall
  rcases hall w with ⟨v, hv, hi, hs⟩
  have eq1 : Expr.bLit b1 = v := steps_normal_unique h1 (.vBool b1) hi hv
  have eq2 : Expr.bLit b2 = v := steps_normal_unique h2 (.vBool b2) hs hv
  have eqb : Expr.bLit b1 = Expr.bLit b2 := eq1.trans eq2.symm
  injection eqb with h
  exact hne h

end KernelProofs.CoreCalculus
