import interval_math
import sat_math
import kernel_rules
import CodeLinkedProofs

/-!
  Soundness of Lean MODELS of four Osprey checkers (`AlgorithmSoundness.lean`).

  The models below (`AExpr`, `HStmt`, `wp`, `checkResSteps`, `SalsaSnapshot`,
  `mutantKilled`) are written by hand in Lean to mirror `hoare.ospml`,
  `sat.ospml`, `overwatch::Salsa` and `spec_audit.ospml`. Nothing checks that a
  model matches the Osprey code it mirrors. What IS shared with the executed
  code are the leaf functions of `interval_math.lean`, `sat_math.lean` and
  `kernel_rules.lean`, which `osprey` compiles from the same source.

  Proved for the models:
    1. interval evaluation and `wp` are sound for `AExpr`/`BExpr`/`HStmt`, for
       values within 2^62 (`hoare_triple_sound`),
    2. a resolution proof the checker accepts refutes the CNF
       (`verifyResolutionProof_sound`),
    3. a green Salsa cell returns the value a recomputation would, GIVEN the
       invariant that inputs do not change after `changedAt` (a hypothesis of
       the structure, not proved of the engine),
    4. a specification that accepts everything survives the always-true mutant,
       and no weakened probe means `newSpec p -> oldSpec p` on the probes.

  No `sorry`, no axioms beyond Lean's own.
-/

namespace KernelProofs.Algorithms

open proof.IntervalMath
open proof.SatMath
open proof.KernelRules
open KernelProofs.CodeLinked

-- ============================================================================
-- 1. Hoare Logic + Dijkstra WP + Cousot Interval Abstract Interpretation
-- ============================================================================

inductive AExpr where
  | lit (n : Int64)
  | var (name : String)
  | add (a b : AExpr)
  | sub (a b : AExpr)

inductive BExpr where
  | bTrue
  | bFalse
  | eq (a b : AExpr)
  | lt (a b : AExpr)
  | le (a b : AExpr)
  | bNot (p : BExpr)
  | bAnd (p q : BExpr)
  | bOr (p q : BExpr)

inductive HStmt where
  | skip
  | assign (v : String) (e : AExpr)
  | seq (s1 s2 : HStmt)
  | ite (c : BExpr) (t f : HStmt)
  | assertStmt (p : BExpr)

inductive Interval where
  | bot
  | range (lo hi : Int64)

abbrev State := String → Int64
abbrev IEnv := String → Interval

def updateState (st : State) (v : String) (val : Int64) : State :=
  fun x => if x == v then val else st x

def inInterval (iv : Interval) (x : Int64) : Prop :=
  match iv with
  | .bot => False
  | .range lo hi => iContains lo hi x = true

def stateMatchesIEnv (ienv : IEnv) (st : State) : Prop :=
  ∀ v, inInterval (ienv v) (st v)

def iAdd (a b : Interval) : Interval :=
  match a, b with
  | .range la ha, .range lb hb => .range (iAddLo la lb) (iAddHi ha hb)
  | _, _ => .bot

def iSub (a b : Interval) : Interval :=
  match a, b with
  | .range la ha, .range lb hb => .range (iSubLo la hb) (iSubHi ha lb)
  | _, _ => .bot

def evalA (st : State) : AExpr → Int64
  | .lit n => n
  | .var x => st x
  | .add a b => iAddLo (evalA st a) (evalA st b)
  | .sub a b => iSubLo (evalA st a) (evalA st b)

def evalIntervalA (ienv : IEnv) : AExpr → Interval
  | .lit n => .range n n
  | .var x => ienv x
  | .add a b => iAdd (evalIntervalA ienv a) (evalIntervalA ienv b)
  | .sub a b => iSub (evalIntervalA ienv a) (evalIntervalA ienv b)

/-- Overflow-freedom side-condition on an abstract interval tree. -/
def SafeInterval : Interval → Prop
  | .bot => True
  | .range lo hi => SafeInt64 lo ∧ SafeInt64 hi

def SafeExprA (ienv : IEnv) : AExpr → Prop
  | .lit n => SafeInt64 n
  | .var x => SafeInterval (ienv x)
  | .add a b => SafeExprA ienv a ∧ SafeExprA ienv b ∧
      SafeInterval (evalIntervalA ienv a) ∧ SafeInterval (evalIntervalA ienv b)
  | .sub a b => SafeExprA ienv a ∧ SafeExprA ienv b ∧
      SafeInterval (evalIntervalA ienv a) ∧ SafeInterval (evalIntervalA ienv b)

theorem evalIntervalA_sound (ienv : IEnv) (st : State) (hst : stateMatchesIEnv ienv st) :
    ∀ e, SafeExprA ienv e → inInterval (evalIntervalA ienv e) (evalA st e)
  | .lit n, _ => by
      simp only [evalIntervalA, evalA, inInterval, iContains_iff]
      exact ⟨Int.le_refl _, Int.le_refl _⟩
  | .var x, _ => hst x
  | .add a b, ⟨hsa, hsb, hiva, hivb⟩ => by
      have ha := evalIntervalA_sound ienv st hst a hsa
      have hb := evalIntervalA_sound ienv st hst b hsb
      simp only [evalIntervalA, evalA, iAdd] at hiva hivb ⊢
      cases hia : evalIntervalA ienv a with
      | bot => rw [hia] at ha; exact False.elim ha
      | range la ha' =>
        cases hib : evalIntervalA ienv b with
        | bot => rw [hib] at hb; exact False.elim hb
        | range lb hb' =>
          rw [hia] at ha hiva; rw [hib] at hb hivb
          exact iAdd_sound la ha' lb hb' (evalA st a) (evalA st b) hiva.1 hiva.2 hivb.1 hivb.2 ha hb
  | .sub a b, ⟨hsa, hsb, hiva, hivb⟩ => by
      have ha := evalIntervalA_sound ienv st hst a hsa
      have hb := evalIntervalA_sound ienv st hst b hsb
      simp only [evalIntervalA, evalA, iSub] at hiva hivb ⊢
      cases hia : evalIntervalA ienv a with
      | bot => rw [hia] at ha; exact False.elim ha
      | range la ha' =>
        cases hib : evalIntervalA ienv b with
        | bot => rw [hib] at hb; exact False.elim hb
        | range lb hb' =>
          rw [hia] at ha hiva; rw [hib] at hb hivb
          exact iSub_sound la ha' lb hb' (evalA st a) (evalA st b) hiva.1 hiva.2 hivb.1 hivb.2 ha hb

def evalB (st : State) : BExpr → Bool
  | .bTrue => true
  | .bFalse => false
  | .eq a b => evalA st a == evalA st b
  | .lt a b => evalA st a < evalA st b
  | .le a b => evalA st a <= evalA st b
  | .bNot p => !(evalB st p)
  | .bAnd p q => evalB st p && evalB st q
  | .bOr p q => evalB st p || evalB st q

def intervalEqAlways : Interval → Interval → Bool
  | .bot, _ => true
  | _, .bot => true
  | .range la ha, .range lb hb => iEqAlways la ha lb hb

def intervalLtAlways : Interval → Interval → Bool
  | .bot, _ => true
  | _, .bot => true
  | .range _ ha, .range lb _ => iLtAlways ha lb

def intervalLeAlways : Interval → Interval → Bool
  | .bot, _ => true
  | _, .bot => true
  | .range _ ha, .range lb _ => iLeAlways ha lb

def intervalDisjoint : Interval → Interval → Bool
  | .bot, _ => true
  | _, .bot => true
  | .range la ha, .range lb hb => iDisjoint la ha lb hb

mutual
  def abstractValid (ienv : IEnv) : BExpr → Bool
    | .bTrue => true
    | .bFalse => false
    | .eq a b => intervalEqAlways (evalIntervalA ienv a) (evalIntervalA ienv b)
    | .lt a b => intervalLtAlways (evalIntervalA ienv a) (evalIntervalA ienv b)
    | .le a b => intervalLeAlways (evalIntervalA ienv a) (evalIntervalA ienv b)
    | .bNot p => abstractUnsat ienv p
    | .bAnd p q => abstractValid ienv p && abstractValid ienv q
    | .bOr p q => abstractValid ienv p || abstractValid ienv q

  def abstractUnsat (ienv : IEnv) : BExpr → Bool
    | .bTrue => false
    | .bFalse => true
    | .eq a b => intervalDisjoint (evalIntervalA ienv a) (evalIntervalA ienv b)
    | .lt a b => intervalLeAlways (evalIntervalA ienv b) (evalIntervalA ienv a)
    | .le a b => intervalLtAlways (evalIntervalA ienv b) (evalIntervalA ienv a)
    | .bNot p => abstractValid ienv p
    | .bAnd p q => abstractUnsat ienv p || abstractUnsat ienv q
    | .bOr p q => abstractUnsat ienv p && abstractUnsat ienv q
end

def SafeExprB (ienv : IEnv) : BExpr → Prop
  | .bTrue => True
  | .bFalse => True
  | .eq a b => SafeExprA ienv a ∧ SafeExprA ienv b
  | .lt a b => SafeExprA ienv a ∧ SafeExprA ienv b
  | .le a b => SafeExprA ienv a ∧ SafeExprA ienv b
  | .bNot p => SafeExprB ienv p
  | .bAnd p q => SafeExprB ienv p ∧ SafeExprB ienv q
  | .bOr p q => SafeExprB ienv p ∧ SafeExprB ienv q

theorem abstract_sound (ienv : IEnv) (st : State) (hst : stateMatchesIEnv ienv st) :
    ∀ b, SafeExprB ienv b →
      (abstractValid ienv b = true → evalB st b = true) ∧
      (abstractUnsat ienv b = true → evalB st b = false)
  | .bTrue, _ => ⟨fun _ => rfl, fun h => (by cases h)⟩
  | .bFalse, _ => ⟨fun h => (by cases h), fun _ => rfl⟩
  | .eq a c, ⟨hsa, hsc⟩ => by
      have ha := evalIntervalA_sound ienv st hst a hsa
      have hc := evalIntervalA_sound ienv st hst c hsc
      constructor
      · intro hv
        simp only [abstractValid, intervalEqAlways] at hv
        simp only [evalB, beq_iff_eq]
        cases hia : evalIntervalA ienv a with
        | bot => rw [hia] at ha; exact False.elim ha
        | range la ha' =>
          cases hic : evalIntervalA ienv c with
          | bot => rw [hic] at hc; exact False.elim hc
          | range lc hc' =>
            rw [hia] at ha hv; rw [hic] at hc hv
            exact iEqAlways_sound la ha' lc hc' (evalA st a) (evalA st c) hv ha hc
      · intro hu
        simp only [abstractUnsat, intervalDisjoint] at hu
        simp only [evalB]
        cases hia : evalIntervalA ienv a with
        | bot => rw [hia] at ha; exact False.elim ha
        | range la ha' =>
          cases hic : evalIntervalA ienv c with
          | bot => rw [hic] at hc; exact False.elim hc
          | range lc hc' =>
            rw [hia] at ha hu; rw [hic] at hc hu
            cases heq : (evalA st a == evalA st c)
            · rfl
            · have heq' := beq_iff_eq.mp heq
              rw [heq'] at ha
              exact False.elim (iDisjoint_sound la ha' lc hc' (evalA st c) hu ⟨ha, hc⟩)
  | .lt a c, ⟨hsa, hsc⟩ => by
      have ha := evalIntervalA_sound ienv st hst a hsa
      have hc := evalIntervalA_sound ienv st hst c hsc
      constructor
      · intro hv
        simp only [abstractValid, intervalLtAlways] at hv
        simp only [evalB]
        cases hia : evalIntervalA ienv a with
        | bot => rw [hia] at ha; exact False.elim ha
        | range la ha' =>
          cases hic : evalIntervalA ienv c with
          | bot => rw [hic] at hc; exact False.elim hc
          | range lc hc' =>
            rw [hia] at ha hv; rw [hic] at hc hv
            have hlt := iLtAlways_sound la ha' lc hc' (evalA st a) (evalA st c) hv ha hc
            simpa using hlt
      · intro hu
        simp only [abstractUnsat, intervalLeAlways] at hu
        simp only [evalB]
        cases hia : evalIntervalA ienv a with
        | bot => rw [hia] at ha; exact False.elim ha
        | range la ha' =>
          cases hic : evalIntervalA ienv c with
          | bot => rw [hic] at hc; exact False.elim hc
          | range lc hc' =>
            rw [hia] at ha hu; rw [hic] at hc hu
            have hle := iLeAlways_sound lc hc' la ha' (evalA st c) (evalA st a) hu hc ha
            have hleInt := Int64.le_iff_toInt_le.mp hle
            simp only [decide_eq_false_iff_not, Int64.lt_iff_toInt_lt]
            omega
  | .le a c, ⟨hsa, hsc⟩ => by
      have ha := evalIntervalA_sound ienv st hst a hsa
      have hc := evalIntervalA_sound ienv st hst c hsc
      constructor
      · intro hv
        simp only [abstractValid, intervalLeAlways] at hv
        simp only [evalB]
        cases hia : evalIntervalA ienv a with
        | bot => rw [hia] at ha; exact False.elim ha
        | range la ha' =>
          cases hic : evalIntervalA ienv c with
          | bot => rw [hic] at hc; exact False.elim hc
          | range lc hc' =>
            rw [hia] at ha hv; rw [hic] at hc hv
            have hle := iLeAlways_sound la ha' lc hc' (evalA st a) (evalA st c) hv ha hc
            simpa using hle
      · intro hu
        simp only [abstractUnsat, intervalLtAlways] at hu
        simp only [evalB]
        cases hia : evalIntervalA ienv a with
        | bot => rw [hia] at ha; exact False.elim ha
        | range la ha' =>
          cases hic : evalIntervalA ienv c with
          | bot => rw [hic] at hc; exact False.elim hc
          | range lc hc' =>
            rw [hia] at ha hu; rw [hic] at hc hu
            have hlt := iLtAlways_sound lc hc' la ha' (evalA st c) (evalA st a) hu hc ha
            have hltInt := Int64.lt_iff_toInt_lt.mp hlt
            simp only [decide_eq_false_iff_not, Int64.le_iff_toInt_le]
            omega
  | .bNot p, hsp => by
      have ⟨hv, hu⟩ := abstract_sound ienv st hst p hsp
      constructor
      · intro h; simp only [abstractValid] at h; simp [evalB, hu h]
      · intro h; simp only [abstractUnsat] at h; simp [evalB, hv h]
  | .bAnd p q, ⟨hsp, hsq⟩ => by
      have ⟨hvp, hup⟩ := abstract_sound ienv st hst p hsp
      have ⟨hvq, huq⟩ := abstract_sound ienv st hst q hsq
      constructor
      · intro h
        simp only [abstractValid, Bool.and_eq_true] at h
        simp [evalB, hvp h.1, hvq h.2]
      · intro h
        simp only [abstractUnsat, Bool.or_eq_true] at h
        rcases h with hp | hq
        · simp [evalB, hup hp]
        · simp [evalB, huq hq]
  | .bOr p q, ⟨hsp, hsq⟩ => by
      have ⟨hvp, hup⟩ := abstract_sound ienv st hst p hsp
      have ⟨hvq, huq⟩ := abstract_sound ienv st hst q hsq
      constructor
      · intro h
        simp only [abstractValid, Bool.or_eq_true] at h
        rcases h with hp | hq
        · simp [evalB, hvp hp]
        · simp [evalB, hvq hq]
      · intro h
        simp only [abstractUnsat, Bool.and_eq_true] at h
        simp [evalB, hup h.1, huq h.2]

def substA (v : String) (repl : AExpr) : AExpr → AExpr
  | .lit n => .lit n
  | .var x => if x == v then repl else .var x
  | .add a b => .add (substA v repl a) (substA v repl b)
  | .sub a b => .sub (substA v repl a) (substA v repl b)

def substB (v : String) (repl : AExpr) : BExpr → BExpr
  | .bTrue => .bTrue
  | .bFalse => .bFalse
  | .eq a b => .eq (substA v repl a) (substA v repl b)
  | .lt a b => .lt (substA v repl a) (substA v repl b)
  | .le a b => .le (substA v repl a) (substA v repl b)
  | .bNot p => .bNot (substB v repl p)
  | .bAnd p q => .bAnd (substB v repl p) (substB v repl q)
  | .bOr p q => .bOr (substB v repl p) (substB v repl q)

theorem evalA_substA (st : State) (v : String) (repl : AExpr) :
    ∀ e, evalA st (substA v repl e) = evalA (updateState st v (evalA st repl)) e
  | .lit _ => rfl
  | .var x => by
      simp only [substA, updateState, evalA]
      split <;> rfl
  | .add a b => by simp only [substA, evalA, evalA_substA st v repl a, evalA_substA st v repl b]
  | .sub a b => by simp only [substA, evalA, evalA_substA st v repl a, evalA_substA st v repl b]

theorem evalB_substB (st : State) (v : String) (repl : AExpr) :
    ∀ b, evalB st (substB v repl b) = evalB (updateState st v (evalA st repl)) b
  | .bTrue => rfl
  | .bFalse => rfl
  | .eq a b => by simp only [substB, evalB, evalA_substA]
  | .lt a b => by simp only [substB, evalB, evalA_substA]
  | .le a b => by simp only [substB, evalB, evalA_substA]
  | .bNot p => by simp only [substB, evalB, evalB_substB st v repl p]
  | .bAnd p q => by simp only [substB, evalB, evalB_substB st v repl p, evalB_substB st v repl q]
  | .bOr p q => by simp only [substB, evalB, evalB_substB st v repl p, evalB_substB st v repl q]

def wp : HStmt → BExpr → BExpr
  | .skip, q => q
  | .assign v e, q => substB v e q
  | .seq s1 s2, q => wp s1 (wp s2 q)
  | .ite c t f, q => .bAnd (.bOr (.bNot c) (wp t q)) (.bOr c (wp f q))
  | .assertStmt p, q => .bAnd p q

def exec (st : State) : HStmt → State
  | .skip => st
  | .assign v e => updateState st v (evalA st e)
  | .seq s1 s2 => exec (exec st s1) s2
  | .ite c t f => if evalB st c then exec st t else exec st f
  | .assertStmt _ => st

theorem wp_sound : ∀ (s : HStmt) (q : BExpr) (st : State),
    evalB st (wp s q) = true → evalB (exec st s) q = true
  | .skip, _, _, h => h
  | .assign v e, q, st, h => by
      simp only [wp, exec] at h ⊢
      rwa [← evalB_substB st v e q]
  | .seq s1 s2, q, st, h => by
      simp only [wp, exec] at h ⊢
      exact wp_sound s2 q (exec st s1) (wp_sound s1 (wp s2 q) st h)
  | .ite c t f, q, st, h => by
      simp only [wp, evalB, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true'] at h
      simp only [exec]
      cases hc : evalB st c
      · simp only [Bool.false_eq_true, ↓reduceIte]
        have hf : evalB st (wp f q) = true := by
          rcases h.2 with hcf | hwf
          · rw [hc] at hcf; cases hcf
          · exact hwf
        exact wp_sound f q st hf
      · simp only [↓reduceIte]
        have ht : evalB st (wp t q) = true := by
          rcases h.1 with hct | hwt
          · rw [hc] at hct; cases hct
          · exact hwt
        exact wp_sound t q st ht
  | .assertStmt p, q, st, h => by
      simp only [wp, evalB, Bool.and_eq_true] at h
      exact h.2

/-- End-to-end Hoare Triple Soundness: if Cousot interval abstract interpretation
    discharges Dijkstra `wp(s, q)` on `preEnv`, then EVERY concrete state matching
    `preEnv` satisfies postcondition `q` after executing `s`. -/
theorem hoare_triple_sound (preEnv : IEnv) (s : HStmt) (q : BExpr)
    (hsafe : SafeExprB preEnv (wp s q))
    (hvalid : abstractValid preEnv (wp s q) = true)
    (st : State) (hst : stateMatchesIEnv preEnv st) :
    evalB (exec st s) q = true := by
  have hvc := (abstract_sound preEnv st hst (wp s q) hsafe).1 hvalid
  exact wp_sound s q st hvc

-- ============================================================================
-- 2. Full List-Level SAT Model Checker & Robinson Resolution Soundness
-- ============================================================================

structure SatLit where
  satVar : String
  satNeg : Bool
  deriving DecidableEq

abbrev Clause := List SatLit
abbrev Cnf := List Clause
abbrev Valuation := String → Bool

structure ResStep where
  resLeft : Clause
  resRight : Clause
  resPivot : String
  resOut : Clause

def evalLitM (m : Valuation) (l : SatLit) : Bool :=
  evalLitBool l.satNeg (m l.satVar)

def satClause (m : Valuation) (cl : Clause) : Bool :=
  cl.foldl (fun acc l => clauseAccStep acc (evalLitM m l)) false

def satCnf (m : Valuation) (cnf : Cnf) : Bool :=
  cnf.foldl (fun acc cl => cnfAccStep acc (satClause m cl)) true

private theorem foldl_or_eq_true (m : Valuation) (cl : Clause) (init : Bool) :
    cl.foldl (fun acc l => clauseAccStep acc (evalLitM m l)) init = true ↔
      init = true ∨ ∃ l ∈ cl, evalLitM m l = true := by
  induction cl generalizing init with
  | nil => simp
  | cons hd tl ih =>
    rw [List.foldl_cons, ih]
    simp only [clauseAccStep, Bool.or_eq_true, List.mem_cons]
    constructor
    · intro h
      rcases h with (hi | hhd) | ⟨l, hl, he⟩
      · exact Or.inl hi
      · exact Or.inr ⟨hd, Or.inl rfl, hhd⟩
      · exact Or.inr ⟨l, Or.inr hl, he⟩
    · intro h
      rcases h with hi | ⟨l, rfl | htl, he⟩
      · exact Or.inl (Or.inl hi)
      · exact Or.inl (Or.inr he)
      · exact Or.inr ⟨l, htl, he⟩

theorem satClause_iff (m : Valuation) (cl : Clause) :
    satClause m cl = true ↔ ∃ l ∈ cl, evalLitM m l = true := by
  unfold satClause
  rw [foldl_or_eq_true]
  simp

private theorem foldl_and_eq_true (m : Valuation) (cnf : Cnf) (init : Bool) :
    cnf.foldl (fun acc cl => cnfAccStep acc (satClause m cl)) init = true ↔
      init = true ∧ ∀ cl ∈ cnf, satClause m cl = true := by
  induction cnf generalizing init with
  | nil => simp
  | cons hd tl ih =>
    rw [List.foldl_cons, ih]
    simp only [cnfAccStep, Bool.and_eq_true, List.mem_cons]
    constructor
    · intro ⟨⟨hi, hhd⟩, htl⟩
      refine ⟨hi, fun cl hcl => ?_⟩
      rcases hcl with rfl | hmem
      · exact hhd
      · exact htl cl hmem
    · intro ⟨hi, hall⟩
      exact ⟨⟨hi, hall hd (Or.inl rfl)⟩, fun cl hmem => hall cl (Or.inr hmem)⟩

theorem verifyModel_sound (m : Valuation) (cnf : Cnf) :
    satCnf m cnf = true ↔ ∀ cl ∈ cnf, satClause m cl = true := by
  unfold satCnf
  rw [foldl_and_eq_true]
  simp

def resolveBinary (posClause negClause : Clause) (pivot : String) : Clause :=
  let pPos : SatLit := ⟨pivot, false⟩
  let pNeg : SatLit := ⟨pivot, true⟩
  (posClause.filter (fun l => l != pPos)) ++ (negClause.filter (fun l => l != pNeg))

def sameClause (a b : Clause) : Bool :=
  a.all (fun l => b.contains l) && b.all (fun l => a.contains l)

private theorem satClause_of_sameClause (m : Valuation) {a b : Clause}
    (hs : sameClause a b = true) (ha : satClause m a = true) :
    satClause m b = true := by
  rw [satClause_iff] at ha ⊢
  rcases ha with ⟨l, hmem, hev⟩
  unfold sameClause at hs
  simp only [Bool.and_eq_true, List.all_eq_true, List.contains_eq_mem, decide_eq_true_eq] at hs
  exact ⟨l, hs.1 l hmem, hev⟩

/-- Exact Robinson Binary Resolution Soundness (even if parents are tautological!):
    any valuation satisfying both `posClause` and `negClause` MUST satisfy
    `(posClause \ {pivot}) ∪ (negClause \ {!pivot})`. -/
theorem resolveBinary_sound (m : Valuation) (posClause negClause : Clause) (pivot : String)
    (hL : satClause m posClause = true) (hR : satClause m negClause = true) :
    satClause m (resolveBinary posClause negClause pivot) = true := by
  rw [satClause_iff] at hL hR ⊢
  rcases hL with ⟨l1, h1m, h1e⟩
  rcases hR with ⟨l2, h2m, h2e⟩
  by_cases h1p : l1 = ⟨pivot, false⟩
  · by_cases h2n : l2 = ⟨pivot, true⟩
    · -- Impossible: `m pivot` cannot simultaneously be `true` and `false`!
      subst h1p; subst h2n
      simp only [evalLitM, evalLitBool] at h1e h2e
      cases hm : m pivot <;> simp [hm] at h1e h2e
    · refine ⟨l2, ?_, h2e⟩
      unfold resolveBinary
      simp [List.mem_append, List.mem_filter, h2m, h2n]
  · refine ⟨l1, ?_, h1e⟩
    unfold resolveBinary
    simp [List.mem_append, List.mem_filter, h1m, h1p]

def clauseInList (known : Cnf) (target : Clause) : Bool :=
  known.any (fun cl => sameClause cl target)

def hasEmptyClause (known : Cnf) : Bool :=
  known.any (fun cl => cl.isEmpty)

def checkResSteps (known : Cnf) : List ResStep → Bool
  | [] => hasEmptyClause known
  | st :: rest =>
    let pPos : SatLit := ⟨st.resPivot, false⟩
    let pNeg : SatLit := ⟨st.resPivot, true⟩
    let sidesOk := pivotSidesValid
      (st.resLeft.contains pPos) (st.resRight.contains pNeg)
      (st.resLeft.contains pNeg) (st.resRight.contains pPos)
    let dir1 := sidesOk && st.resLeft.contains pPos && st.resRight.contains pNeg &&
                sameClause (resolveBinary st.resLeft st.resRight st.resPivot) st.resOut
    let dir2 := sidesOk && st.resLeft.contains pNeg && st.resRight.contains pPos &&
                sameClause (resolveBinary st.resRight st.resLeft st.resPivot) st.resOut
    if resolutionStepOk (clauseInList known st.resLeft) (clauseInList known st.resRight) dir1 dir2 then
      checkResSteps (known ++ [st.resOut]) rest
    else
      false

def verifyResolutionProof (cnf : Cnf) (steps : List ResStep) : Bool :=
  if hasEmptyClause cnf then true else checkResSteps cnf steps

private theorem sat_of_clauseInList (m : Valuation) {known : Cnf} {target : Clause}
    (hk : ∀ cl ∈ known, satClause m cl = true) (hin : clauseInList known target = true) :
    satClause m target = true := by
  unfold clauseInList at hin
  rw [List.any_eq_true] at hin
  rcases hin with ⟨cl, hmem, hsame⟩
  exact satClause_of_sameClause m hsame (hk cl hmem)

private theorem not_sat_if_hasEmptyClause (m : Valuation) {known : Cnf}
    (hk : ∀ cl ∈ known, satClause m cl = true) (he : hasEmptyClause known = true) :
    False := by
  unfold hasEmptyClause at he
  rw [List.any_eq_true] at he
  rcases he with ⟨cl, hmem, hempty⟩
  have hcl : cl = [] := List.isEmpty_iff.mp hempty
  subst hcl
  have hs := hk [] hmem
  rw [satClause_iff] at hs
  rcases hs with ⟨_, hno, _⟩
  cases hno

private theorem checkResSteps_sound (m : Valuation) :
    ∀ (steps : List ResStep) (known : Cnf),
      (∀ cl ∈ known, satClause m cl = true) →
      checkResSteps known steps = true →
      False
  | [], known, hk, hchk => not_sat_if_hasEmptyClause m hk hchk
  | st :: rest, known, hk, hchk => by
      simp only [checkResSteps] at hchk
      split at hchk
      · rename_i hok
        rw [resolutionStepOk_requires_known_and_dir] at hok
        rcases hok with ⟨hLeftIn, hRightIn, hDir1 | hDir2⟩
        · have hL := sat_of_clauseInList m hk hLeftIn
          have hR := sat_of_clauseInList m hk hRightIn
          simp only [Bool.and_eq_true] at hDir1
          have hRes := resolveBinary_sound m st.resLeft st.resRight st.resPivot hL hR
          have hOut := satClause_of_sameClause m hDir1.2 hRes
          refine checkResSteps_sound m rest (known ++ [st.resOut]) ?_ hchk
          intro cl hcl
          rw [List.mem_append, List.mem_singleton] at hcl
          rcases hcl with hm | rfl
          · exact hk cl hm
          · exact hOut
        · have hL := sat_of_clauseInList m hk hLeftIn
          have hR := sat_of_clauseInList m hk hRightIn
          simp only [Bool.and_eq_true] at hDir2
          have hRes := resolveBinary_sound m st.resRight st.resLeft st.resPivot hR hL
          have hOut := satClause_of_sameClause m hDir2.2 hRes
          refine checkResSteps_sound m rest (known ++ [st.resOut]) ?_ hchk
          intro cl hcl
          rw [List.mem_append, List.mem_singleton] at hcl
          rcases hcl with hm | rfl
          · exact hk cl hm
          · exact hOut
      · cases hchk

/-- Full Arbitrary-Length Robinson Resolution Refutation Soundness:
    if `verifyResolutionProof cnf steps = true`, NO valuation satisfies `cnf`! -/
theorem verifyResolutionProof_sound (cnf : Cnf) (steps : List ResStep)
    (hproof : verifyResolutionProof cnf steps = true) :
    ¬ ∃ m : Valuation, satCnf m cnf = true := by
  intro ⟨m, hsat⟩
  have hk : ∀ cl ∈ cnf, satClause m cl = true := (verifyModel_sound m cnf).mp hsat
  unfold verifyResolutionProof at hproof
  split at hproof
  · rename_i he
    exact not_sat_if_hasEmptyClause m hk he
  · exact checkResSteps_sound m steps cnf hk hproof

-- ============================================================================
-- 3. Salsa Red-Green Memoization & Output-Hash Early-Cutoff Soundness
-- ============================================================================

structure SalsaSnapshot (α β : Type) where
  inputAt : Int64 → α
  changedAt : Int64
  eval : α → β
  /-- Invariant: input values do not change between `changedAt` and any later revision `r`. -/
  stable : ∀ r1 r2 : Int64, changedAt.toInt ≤ r1.toInt → r1.toInt ≤ r2.toInt → inputAt r1 = inputAt r2

/-- Salsa Red-Green Soundness: whenever `salsaDepFresh dep.changedAt verifiedAt = true`
    (the exact Lean `[MATH-CODE]` function executed by `overwatch::Salsa`), evaluating the
    deterministic query at `curRev >= verifiedAt` yields the EXACT same output as the cached
    value computed at `verifiedAt`! -/
theorem salsa_red_green_sound {α β : Type} (snap : SalsaSnapshot α β)
    (verifiedAt curRev : Int64)
    (hGreen : salsaDepFresh snap.changedAt verifiedAt = true)
    (hMono : verifiedAt.toInt ≤ curRev.toInt) :
    snap.eval (snap.inputAt curRev) = snap.eval (snap.inputAt verifiedAt) := by
  unfold salsaDepFresh at hGreen
  have hle : snap.changedAt.toInt ≤ verifiedAt.toInt := by
    simpa [Int64.le_iff_toInt_le] using hGreen
  have heq := snap.stable verifiedAt curRev hle hMono
  exact congrArg snap.eval heq.symm

/-- Salsa Output-Hash Early-Cutoff Soundness: if a recomputed derived cell produces the
    same output hash (`outCur == outPrev`), `salsaNextChangedAt true prevChanged curRev`
    preserves `prevChanged` AND the derived output equality holds across `[prevChanged, curRev]`. -/
theorem salsa_early_cutoff_sound {β : Type} [DecidableEq β]
    (outAt : Int64 → β) (prevChanged verifiedAt curRev : Int64)
    (hPrev : outAt verifiedAt = outAt prevChanged)
    (hSame : outAt curRev = outAt verifiedAt) :
    salsaNextChangedAt true prevChanged curRev = prevChanged ∧
    outAt curRev = outAt (salsaNextChangedAt true prevChanged curRev) := by
  exact ⟨rfl, hSame.trans hPrev⟩

-- ============================================================================
-- 4. SpecAudit Non-Vacuity (`Some LIMIT` Trap Kill) & Anti-Weakening Soundness
-- ============================================================================

def mutantKilled (spec mutant : String → Bool) (probes : List String) : Bool :=
  probes.any (fun p => mutant p != spec p)

def countSurvived (spec : String → Bool) (mutants : List (String → Bool)) (probes : List String) : Nat :=
  (mutants.filter (fun m => !(mutantKilled spec m probes))).length

private theorem mutantKilled_self_false (f : String → Bool) (probes : List String) :
    mutantKilled f f probes = false := by
  unfold mutantKilled
  induction probes with
  | nil => rfl
  | cons hd tl ih =>
    simp only [List.any_cons]
    have hself : (f hd != f hd) = false := by cases f hd <;> rfl
    rw [hself, Bool.false_or]
    exact ih

/-- A specification that accepts everything is rejected:
    A vacuous accept-all spec (`fun _ => true`) can NEVER kill the `always_true_wildcard`
    mutant (`fun _ => true`) on ANY probe list, so `countSurvived >= 1`, and the executed
    `proof.KernelRules.specAuditPasses` gate MUST reject it! -/
theorem specAudit_kills_some_limit_trap (probes : List String) (extraMutants : List (String → Bool))
    (hBound : countSurvived (fun _ => true) ((fun _ => true) :: extraMutants) probes < 2 ^ 63) :
    specAuditPasses
      (Int64.ofInt probes.length)
      (Int64.ofInt (countSurvived (fun _ => true) ((fun _ => true) :: extraMutants) probes)) = false := by
  have hNotKilled : mutantKilled (fun _ => true) (fun _ => true) probes = false :=
    mutantKilled_self_false (fun _ => true) probes
  have hPos : 0 < countSurvived (fun _ => true) ((fun _ => true) :: extraMutants) probes := by
    unfold countSurvived
    simp [hNotKilled]
  have hNeZero : Int64.ofInt (countSurvived (fun _ => true) ((fun _ => true) :: extraMutants) probes) ≠ 0 := by
    intro heq
    have htoInt := congrArg Int64.toInt heq
    have hzero : (0 : Int64).toInt = 0 := by decide
    have hsize : (Int64.size : Int) = ((2 ^ 64 : Nat) : Int) := by decide
    have hmod : (Int64.ofInt (countSurvived (fun _ => true) ((fun _ => true) :: extraMutants) probes : Int)).toInt =
        (countSurvived (fun _ => true) ((fun _ => true) :: extraMutants) probes : Int) := by
      rw [Int64.toInt_ofInt]
      exact Int.bmod_eq_of_le_mul_two (by omega) (by omega)
    omega
  exact specAuditPasses_rejects_surviving_mutant _ _ hNeZero

/-- Anti-Weakening Gate Soundness: no probe triggers `proof.KernelRules.specProbeWeakened`
    if and only if `newSpec` is strictly as strong as `oldSpec` on every probe (`newSpec p → oldSpec p`). -/
theorem anti_weakening_iff_monotone (oldSpec newSpec : String → Bool) (probes : List String) :
    (probes.any (fun p => specProbeWeakened (oldSpec p) (newSpec p)) = false) ↔
      (∀ p ∈ probes, newSpec p = true → oldSpec p = true) := by
  induction probes with
  | nil => simp
  | cons hd tl ih =>
    simp only [List.any_cons, Bool.or_eq_false_iff, ih, List.mem_cons]
    constructor
    · intro ⟨hhd, htl⟩ p hp hnew
      rcases hp with rfl | hmem
      · cases ho : oldSpec p
        · rw [ho, hnew] at hhd; cases hhd
        · rfl
      · exact htl p hmem hnew
    · intro hall
      constructor
      · cases hn : newSpec hd
        · cases oldSpec hd <;> rfl
        · have ho := hall hd (Or.inl rfl) hn
          rw [ho]; rfl
      · intro p hp hnew
        exact hall p (Or.inr hp) hnew

theorem anti_weakening_transitive (s1 s2 s3 : String → Bool) (probes : List String)
    (h12 : ∀ p ∈ probes, s2 p = true → s1 p = true)
    (h23 : ∀ p ∈ probes, s3 p = true → s2 p = true) :
    ∀ p ∈ probes, s3 p = true → s1 p = true :=
  fun p hp h3 => h12 p hp (h23 p hp h3)

end KernelProofs.Algorithms

