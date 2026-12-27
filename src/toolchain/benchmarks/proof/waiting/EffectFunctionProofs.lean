/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Would generate: the compiler's `expand` of `effect fn` into `perform`, `handle` and `mask` ([EFFECTS-FN-SAME]). No
   file or function for it exists yet, so there is no shipped code to tie this to.
   Why not yet: the compiler has no `effect fn`. These theorems are about the hand-written model in EffectFunction.lean
   and say nothing about Osprey. They show why the design of [EFFECTS-FN] hangs together. CI does not run them, and
   nothing may cite them as evidence. Nothing in this folder is linked to shipped code, so nothing here counts.
   When `effect fn` is built, generate the code from these rules, or prove the IR it emits, and delete this file.
   To check them by hand: in tools/, lean -o EffectFunction.olean EffectFunction.lean, then in waiting/,
   LEAN_PATH=../tools lean EffectFunctionProofs.lean -/
import EffectFunction
namespace EffectFunction

/-! ### The expansion -/

theorem names_expand (defs : Defs) (hs : Handlers Exp) : (expandHandlers defs hs).names = hs.names := by
  induction hs with
  | none => rfl
  | on f arm env outside rest _ ih => simp [expandHandlers, Handlers.names, ih]

theorem find_expand (defs : Defs) (f : Nat) (hs : Handlers Exp) :
    (expandHandlers defs hs).find f =
      (hs.find f).map fun (arm, env, outside) => (expand defs outside.names arm, env, expandHandlers defs outside) := by
  induction hs with
  | none => rfl
  | on g arm env outside rest _ ih => simp only [expandHandlers, Handlers.find]; split <;> simp [ih]

theorem skip_expand (defs : Defs) (f : Nat) (hs : Handlers Exp) : expandHandlers defs (hs.skip f) = (expandHandlers defs hs).skip f := by
  induction hs with
  | none => rfl
  | on g arm env outside rest _ ih => simp only [expandHandlers, Handlers.skip]; split <;> simp [expandHandlers, ih]

theorem names_skip {Body : Type} (f : Nat) (hs : Handlers Body) : (hs.skip f).names = hs.names.erase f := by
  induction hs with
  | none => rfl
  | on g arm env outside rest _ ih =>
    simp only [Handlers.skip, Handlers.names, List.erase_cons]
    by_cases h : f = g
    · simp [h]
    · have : ¬ g = f := fun e => h e.symm
      simp [h, this, Handlers.names, ih]

theorem find_none {Body : Type} (f : Nat) (hs : Handlers Body) : hs.find f = none ↔ f ∉ hs.names := by
  induction hs with
  | none => simp [Handlers.find, Handlers.names]
  | on g arm env outside rest _ ih =>
    simp only [Handlers.find, Handlers.names, List.mem_cons, not_or]
    by_cases h : f = g <;> simp [h, ih]

theorem skip_absent {Body : Type} (f : Nat) (hs : Handlers Body) (h : f ∉ hs.names) : hs.skip f = hs := by
  induction hs with
  | none => rfl
  | on g arm env outside rest _ ih =>
    simp only [Handlers.names, List.mem_cons, not_or] at h
    simp [Handlers.skip, h.1, ih h.2]

/-- The expansion answers and prints what the program does, whatever is handled around it. -/
theorem expand_eval (defs : Defs) (goC : Handlers Core → List String → Core → Answer)
    (go : Handlers Exp → List String → Exp → Answer)
    (same : ∀ hs env e, goC (expandHandlers defs hs) env (expand defs hs.names e) = go hs env e) (e : Exp) :
    ∀ hs env, (expand defs hs.names e).eval (copiesOf defs) goC (expandHandlers defs hs) env = e.eval defs go hs env := by
  induction e with
  | lit | var => intros; rfl
  | join a b iha ihb => intro hs env; simp [expand, Core.eval, Exp.eval, iha, ihb]
  | say a ih | fiber a ih => intro hs env; simp [expand, Core.eval, Exp.eval, ih]
  | call f a ih =>
    intro hs env
    by_cases h : f ∈ hs.names ∨ (defs f).isNone
    · simp only [expand, if_pos h, Core.eval, Exp.eval, ih, find_expand]
      congr; funext x
      cases found : hs.find f with
      | none =>
        have bare := h.resolve_left ((find_none f hs).1 found)
        cases body : defs f <;> simp [body] at bare ⊢
      | some at_ => simp [same]
    · simp only [expand, if_neg h, Core.eval, Exp.eval, ih, (find_none f hs).2 (not_or.1 h).1, copiesOf]
      congr; funext x
      cases defs f <;> simp [same]
  | handle f arm body _ ihb =>
    intro hs env
    exact ihb (.on f arm env hs hs) env
  | mask f a ih =>
    intro hs env
    by_cases h : f ∈ hs.names
    · simp only [expand, if_pos h, Core.eval, Exp.eval, ← names_skip, ← skip_expand, ih]
    · simp only [expand, if_neg h, Exp.eval, skip_absent f hs h, ih]

/-- [EFFECTS-FN-SAME] An effect function adds nothing to what effects can say: every program with effect functions
    is a program without them, with the same answer and the same lines printed. -/
theorem expand_run (defs : Defs) (n : Nat) : ∀ hs env e,
    (expand defs hs.names e).run (copiesOf defs) n (expandHandlers defs hs) env = e.run defs n hs env := by
  induction n with
  | zero => intros; rfl
  | succ n ih => intro hs env e; exact expand_eval defs _ _ ih e hs env

/-! ### Without a handler it is a function -/

theorem expand_plain (defs : Defs) (e : Exp) (h : handlesNothing defs e = true) : expand defs [] e = asFunctions e := by
  induction e with
  | lit | var => rfl
  | join a b iha ihb => simp only [handlesNothing, Bool.and_eq_true] at h; simp [expand, asFunctions, iha h.1, ihb h.2]
  | call f a ih =>
    simp only [handlesNothing, Bool.and_eq_true] at h
    simp [expand, asFunctions, ih h.2, Option.isSome_iff_ne_none.1 h.1]
  | say a ih | fiber a ih | mask f a ih => simp only [handlesNothing] at h; simp [expand, asFunctions, ih h]
  | handle => simp [handlesNothing] at h

/-- [EFFECTS-FN-PLAIN] In a program that handles nothing, `effect fn` and `fn` are the same thing. -/
theorem plain_run (defs : Defs) (quiet : ∀ f body, defs f = some body → handlesNothing defs body = true)
    (e : Exp) (h : handlesNothing defs e = true) (n : Nat) (env : List String) :
    e.run defs n .none env =
      (asFunctions e).run (fun f at_ => if at_ = [] then (defs f).map asFunctions else copiesOf defs f at_) n .none env := by
  have copies : (fun f at_ => if at_ = [] then (defs f).map asFunctions else copiesOf defs f at_) = copiesOf defs := by
    funext f at_
    by_cases empty : at_ = []
    · subst empty
      cases found : defs f with
      | none => simp [copiesOf, found]
      | some body => simp [copiesOf, found, expand_plain defs body (quiet f body found)]
    · simp [empty]
  rw [copies, ← expand_plain defs e h]
  exact (expand_run defs n .none env e).symm

/-! ### The row -/

def Label.open_ (at_ : List Nat) (l : Label) : Prop := at_.count l.1 ≤ l.2
def Entry.open_ (at_ : List Nat) (x : Entry) : Prop := x.need.open_ at_ ∧ ∀ l ∈ x.guards, l.open_ at_

/-- Everything still needed under the handlers `at_` has a body to fall back on. -/
def Covered (defs : Defs) (at_ : List Nat) (row : Row) : Prop :=
  ∀ x ∈ row, x.open_ at_ → (defs x.need.1).isSome

/-- The same for the arms of the active handlers, each where it was installed. -/
def CoveredArms (defs : Defs) (rows : Nat → Row) : Handlers Exp → Prop
  | .none => True
  | .on _ arm _ outside rest =>
    Covered defs outside.names (rowOf rows arm) ∧ CoveredArms defs rows outside ∧ CoveredArms defs rows rest

theorem label_masked (f : Nat) (at_ : List Nat) (l : Label) (h : l.open_ (at_.erase f)) : (l.masked f).open_ at_ := by
  unfold Label.open_ Label.masked at *
  by_cases e : l.1 = f
  · subst e; simp only [if_true, List.count_erase_self] at *; omega
  · rw [List.count_erase_of_ne (by simpa using e)] at h; simpa [e] using h

theorem label_lowered (f : Nat) (at_ : List Nat) (l : Label) (h : l.open_ (f :: at_)) :
    l.met f = false ∧ (l.lowered f).open_ at_ := by
  unfold Label.open_ Label.lowered Label.met at *
  by_cases e : l.1 = f
  · subst e; simp only [List.count_cons_self] at h; simp only [if_true]; constructor
    · simp; omega
    · omega
  · have : ¬ f = l.1 := fun x => e x.symm
    simp [this, e] at *; exact h

theorem covered_mask (defs : Defs) (f : Nat) (at_ : List Nat) (row : Row) (h : Covered defs at_ (row.map (·.masked f))) :
    Covered defs (at_.erase f) row := by
  intro x hx open_
  have := h (x.masked f) (List.mem_map_of_mem hx) ⟨label_masked f at_ _ open_.1, by
    intro l hl
    simp only [Entry.masked, List.mem_map] at hl
    obtain ⟨m, hm, rfl⟩ := hl
    exact label_masked f at_ m (open_.2 m hm)⟩
  simp only [Entry.masked, Label.masked] at this
  split at this <;> exact this

theorem covered_handle (defs : Defs) (f : Nat) (at_ : List Nat) (row : Row) (h : Covered defs at_ (discharge f row)) :
    Covered defs (f :: at_) row := by
  intro x hx open_
  have need := label_lowered f at_ _ open_.1
  have mem : (⟨x.need.lowered f, x.guards.map (·.lowered f)⟩ : Entry) ∈ discharge f row := by
    refine List.mem_map.2 ⟨x, List.mem_filter.2 ⟨hx, ?_⟩, rfl⟩
    simp only [need.1, Bool.false_or, Bool.not_eq_true', List.any_eq_false]
    intro l hl; simp [(label_lowered f at_ l (open_.2 l hl)).1]
  have := h _ mem ⟨need.2, by
    intro l hl
    obtain ⟨m, hm, rfl⟩ := List.mem_map.1 hl
    exact (label_lowered f at_ m (open_.2 m hm)).2⟩
  simp only [Label.lowered] at this
  split at this <;> exact this

theorem covered_append {defs : Defs} {at_ : List Nat} {a b : Row} (h : Covered defs at_ (a ++ b)) :
    Covered defs at_ a ∧ Covered defs at_ b :=
  ⟨fun x hx => h x (List.mem_append_left _ hx), fun x hx => h x (List.mem_append_right _ hx)⟩

theorem covered_skip (defs : Defs) (rows : Nat → Row) (f : Nat) (hs : Handlers Exp) (h : CoveredArms defs rows hs) :
    CoveredArms defs rows (hs.skip f) := by
  induction hs with
  | none => exact h
  | on g arm env outside rest _ ih =>
    simp only [Handlers.skip]; split
    · exact h.2.2
    · exact ⟨h.1, h.2.1, ih h.2.2⟩

theorem covered_find (defs : Defs) (rows : Nat → Row) (f : Nat) (hs : Handlers Exp) (h : CoveredArms defs rows hs)
    (arm : Exp) (env : List String) (outside : Handlers Exp) (found : hs.find f = some (arm, env, outside)) :
    Covered defs outside.names (rowOf rows arm) ∧ CoveredArms defs rows outside := by
  induction hs with
  | none => simp [Handlers.find] at found
  | on g arm' env' outside' rest _ ih =>
    simp only [Handlers.find] at found
    split at found
    · simp only [Option.some.injEq, Prod.mk.injEq] at found
      obtain ⟨rfl, _, rfl⟩ := found; exact ⟨h.1, h.2.1⟩
    · exact ih h.2.2 found

def Handled (r : Answer) : Prop := ∀ f, r ≠ .error (.unhandled f)

theorem handled_next {r : Answer} {k : String → Answer} (h : Handled r) (hk : ∀ v, Handled (k v)) : Handled (r.next k) := by
  intro f
  unfold Answer.next
  cases r with
  | error stop => intro e; exact h f (by simpa using e)
  | ok pair =>
    obtain ⟨v, lines⟩ := pair
    have := hk v f
    simp only
    cases found : k v with
    | error stop => intro e; exact this (by rw [found]; simpa using e)
    | ok _ => simp

theorem handled_ok (v : String) (lines : List String) : Handled (.ok (v, lines)) := fun _ => by simp

theorem covered_eval (defs : Defs) (rows : Nat → Row) (go : Handlers Exp → List String → Exp → Answer)
    (whole : ∀ f body, defs f = some body → ∀ x ∈ rowOf rows body, x ∈ rows f)
    (ih : ∀ hs env e, CoveredArms defs rows hs → Covered defs hs.names (rowOf rows e) → Handled (go hs env e)) (e : Exp) :
    ∀ hs env, CoveredArms defs rows hs → Covered defs hs.names (rowOf rows e) → Handled (e.eval defs go hs env) := by
  induction e with
  | lit | var => intro hs env _ _; exact handled_ok _ _
  | join a b iha ihb =>
    intro hs env arms row
    have := covered_append row
    exact handled_next (iha hs env arms this.1) fun x => handled_next (ihb hs env arms this.2) fun y => handled_ok _ _
  | say a iha => intro hs env arms row; exact handled_next (iha hs env arms row) fun x => handled_ok _ _
  | fiber a iha => intro hs env arms row; exact iha hs env arms row
  | call f a iha =>
    intro hs env arms row
    have parts := covered_append row
    refine handled_next (iha hs env arms parts.1) fun x => ?_
    cases found : hs.find f with
    | some at_ =>
      obtain ⟨arm, scope, outside⟩ := at_
      have := covered_find defs rows f hs arms arm scope outside found
      exact ih outside _ arm this.2 this.1
    | none =>
      have absent : hs.names.count f ≤ 0 := Nat.le_of_eq (List.count_eq_zero.2 ((find_none f hs).1 found))
      cases body : defs f with
      | none =>
        have := parts.2 ⟨(f, 0), []⟩ (List.mem_cons_self) ⟨absent, by simp⟩
        simp [body] at this
      | some b =>
        refine ih hs _ b arms fun y hy open_ => ?_
        exact parts.2 ⟨y.need, (f, 0) :: y.guards⟩
          (List.mem_cons_of_mem _ (List.mem_map.2 ⟨y, whole f b body y hy, rfl⟩))
          ⟨open_.1, by
            intro l hl
            cases List.mem_cons.1 hl with
            | inl e => subst e; exact absent
            | inr h => exact open_.2 l h⟩
  | handle f arm body _ ihb =>
    intro hs env arms row
    have parts := covered_append row
    exact ihb (.on f arm env hs hs) env ⟨parts.1, arms, arms⟩ (covered_handle defs f hs.names _ parts.2)
  | mask f a iha =>
    intro hs env arms row
    refine iha (hs.skip f) env (covered_skip defs rows f hs arms) ?_
    rw [names_skip]; exact covered_mask defs f hs.names _ row

theorem covered_run (defs : Defs) (rows : Nat → Row)
    (whole : ∀ f body, defs f = some body → ∀ x ∈ rowOf rows body, x ∈ rows f) (n : Nat) :
    ∀ hs env e, CoveredArms defs rows hs → Covered defs hs.names (rowOf rows e) → Handled (e.run defs n hs env) := by
  induction n with
  | zero => intro hs env e _ _ f; simp [Exp.run]
  | succ n ih => intro hs env e; exact covered_eval defs rows _ whole ih e hs env

/-! ### A program, checked and run -/

/-- An accepted program never performs an operation that nothing answers, however long it runs. -/
theorem accepted_handled (p : Program) (ok : p.accepted = true) (steps : Nat) (f : Nat) :
    p.entry.run p.defs steps .none [] ≠ .error (.unhandled f) := by
  simp only [Program.accepted, Bool.and_eq_true, List.all_eq_true] at ok
  refine covered_run p.defs (fun f => (p.rows (p.bodies.length + 1)).getD f []) ?_ steps .none [] p.entry trivial ?_ f
  · intro g body found x hx
    have small : g < p.bodies.length := by
      apply Classical.byContradiction; intro big
      simp [Program.defs, List.getD, List.getElem?_eq_none (Nat.le_of_not_lt big)] at found
    have := ok.1 g (List.mem_range.2 small)
    simp only [found, List.all_eq_true] at this
    simpa using this x hx
  · intro x hx _; exact ok.2 x hx

end EffectFunction
