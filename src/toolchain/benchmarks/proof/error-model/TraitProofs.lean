/-
Machine-checked core of the traits proposal (docs/plans/language/traits.md).
Plain Lean 4, no Mathlib. Every public theorem replays in Osprey's own kernel on
gc, arc and wasm through verify_osprey_kernel.sh (`make _check_error_model_proofs`).
Every theorem cites the proposal rule it supports.
-/
namespace TraitSoundness

/-! ## 1. One machine: a trait is an effect whose handler is a dictionary -/

/-- A computation that may perform operations of a signature `(Op, Res)`. -/
inductive Comp (Op : Type) (Res : Op → Type) (A : Type) where
  | ret : A → Comp Op Res A
  | perform : (o : Op) → (Res o → Comp Op Res A) → Comp Op Res A

variable {Op : Type} {Res : Op → Type} {A B C : Type}

def Comp.bind : Comp Op Res A → (A → Comp Op Res B) → Comp Op Res B
  | .ret a, k => k a
  | .perform o c, k => .perform o (fun x => (c x).bind k)

/-- A general effect handler: every clause receives the continuation `k`,
and may call it once, never (abort) or many times. -/
def handle (h : (o : Op) → (Res o → B) → B) (r : A → B) : Comp Op Res A → B
  | .ret a => r a
  | .perform o c => h o (fun x => handle h r (c x))

/-- Trait evidence: a dictionary holding one answer per operation. -/
abbrev Evidence (Op : Type) (Res : Op → Type) := (o : Op) → Res o

/-- Static discharge: replace each operation by the dictionary's answer. -/
def discharge (d : Evidence Op Res) : Comp Op Res A → A
  | .ret a => a
  | .perform o c => discharge d (c (d o))

/-- An implementation viewed as a handler: it resumes exactly once, in tail position. -/
def asHandler (d : Evidence Op Res) : (o : Op) → (Res o → B) → B :=
  fun o k => k (d o)

/-- [TRAIT-EVIDENCE-RECORD], [TRAIT-IMPL-LOWER]: handling a trait as a static effect
and passing its dictionary compute the same value. -/
theorem trait_is_tail_resumptive_effect (d : Evidence Op Res) (r : A → B)
    (m : Comp Op Res A) : handle (asHandler d) r m = r (discharge d m) := by
  induction m with
  | ret a => rfl
  | perform o c ih => simp [handle, discharge, asHandler, ih]

/-- [TRAIT-EVIDENCE-DISCHARGE]: discharge is compositional, so specializing a callee
before or after inlining it into its caller gives the same value. -/
theorem discharge_bind (d : Evidence Op Res) (m : Comp Op Res A)
    (k : A → Comp Op Res B) :
    discharge d (m.bind k) = discharge d (k (discharge d m)) := by
  induction m with
  | ret a => rfl
  | perform o c ih => simp [Comp.bind, discharge, ih]

/-- [TRAIT-DECL-DISTINCT]: effects are strictly more powerful. A handler that aborts
is not the handler of any dictionary, so no trait implementation can express it. -/
theorem abort_is_not_a_trait :
    ∃ h : (o : Unit) → (Unit → Bool) → Bool,
      ∀ d : Evidence Unit (fun _ => Unit), h ≠ asHandler d := by
  refine ⟨fun _ _ => false, fun d heq => ?_⟩
  have := congrFun (congrFun heq ()) (fun _ => true)
  simp [asHandler] at this

/-! ## 2. Coherence: evidence for a constraint is unique, and resolution terminates -/

section Coherence
variable {T : Type}

/-- `rule t ps`: some implementation, instantiated, concludes the constraint at `t`
from the constraints at `ps` (its `where` context). -/
inductive Ev (rule : T → List T → Prop) : T → Type where
  | mk : (t : T) → (ps : List T) → rule t ps →
      ((p : T) → p ∈ ps → Ev rule p) → Ev rule t

/-- [TRAIT-COHERENCE-UNIQUE], [TRAIT-COHERENCE-OVERLAP]: when at most one
implementation applies to any type, two derivations of the same constraint are equal.
Every dictionary is a function of its derivation, so no value's meaning can depend on
how, where or in which module the constraint was solved. -/
theorem coherence (rule : T → List T → Prop)
    (unique : ∀ t ps qs, rule t ps → rule t qs → ps = qs) :
    ∀ (t : T) (a b : Ev rule t), a = b := by
  intro t a
  induction a with
  | mk t ps hr sub ih =>
    intro b
    cases b with
    | mk _ qs hq sub' =>
      have h := unique t ps qs hr hq
      subst h
      congr
      funext p hp
      exact ih p hp (sub' p hp)

/-- [TRAIT-IMPL-TERMINATION]: when every `where` constraint is on a strictly smaller
type than the implementation's head, the search for evidence always terminates. -/
theorem resolution_terminates (rule : T → List T → Prop) (size : T → Nat)
    (smaller : ∀ t ps, rule t ps → ∀ p, p ∈ ps → size p < size t) :
    WellFounded (fun p t => ∃ ps, rule t ps ∧ p ∈ ps) :=
  Subrelation.wf (fun ⟨ps, hr, hp⟩ => smaller _ ps hr _ hp) (InvImage.wf size Nat.lt_wfRel.wf)

end Coherence

/-! ## 3. Laws: the kind of obligation [TRAIT-LAWS] hands to the proof kernel -/

inductive Result (V E : Type) where
  | success : V → Result V E
  | error : E → Result V E

/-- `impl Mappable<Result<_, E>>` from the proposal. -/
def Result.map {E : Type} (f : A → B) : Result A E → Result B E
  | .success v => .success (f v)
  | .error e => .error e

theorem Result.map_id {E : Type} (r : Result A E) : Result.map (fun a => a) r = r := by
  cases r <;> rfl

theorem Result.map_comp {E : Type} (f : A → B) (g : B → C) (r : Result A E) :
    Result.map g (Result.map f r) = Result.map (fun a => g (f a)) r := by
  cases r <;> rfl

/-- `trait Chainable<M<_>>` with its laws. `M` is a container parameter [TRAIT-CONTAINER-PARAM]. -/
structure Chainable (M : Type → Type) where
  pure : {A : Type} → A → M A
  flatMap : {A B : Type} → M A → (A → M B) → M B
  left_id : ∀ {A B : Type} (a : A) (k : A → M B), flatMap (pure a) k = k a
  right_id : ∀ {A : Type} (m : M A), flatMap m pure = m
  assoc : ∀ {A B C : Type} (m : M A) (k : A → M B) (j : B → M C),
    flatMap (flatMap m k) j = flatMap m (fun a => flatMap (k a) j)

/-- The default `map` a `Chainable` gives its `Mappable` superclass [TRAIT-DEFAULT]. -/
def Chainable.map {M : Type → Type} (c : Chainable M) (m : M A) (f : A → B) : M B :=
  c.flatMap m (fun a => c.pure (f a))

/-- [TRAIT-SUPER], [TRAIT-DEFAULT]: the superclass laws follow from the subclass laws,
so a defaulted `map` never needs a separate proof per implementation. -/
theorem Chainable.map_id {M : Type → Type} (c : Chainable M) (m : M A) :
    c.map m (fun a => a) = m := c.right_id m

theorem Chainable.map_comp {M : Type → Type} (c : Chainable M) (m : M A)
    (f : A → B) (g : B → C) : c.map (c.map m f) g = c.map m (fun a => g (f a)) := by
  simp [Chainable.map, c.assoc, c.left_id]

/-! ## 4. Purity: a trait call performs nothing [TRAIT-DECL-PURE] -/

section Purity
variable {Op2 : Type} {Res2 : Op2 → Type}

/-- Discharge where each implementation arm is itself a computation in the row
`(Op2, Res2)`. The row an arm is checked against is the signature of its `Comp`. -/
def dischargeWith (impl : (o : Op) → Comp Op2 Res2 (Res o)) :
    Comp Op Res A → Comp Op2 Res2 A
  | .ret a => .ret a
  | .perform o c => (impl o).bind (fun x => dischargeWith impl (c x))

/-- A computation in the empty row is a value: there is no operation it could perform. -/
theorem empty_row_is_pure {R : Empty → Type} (m : Comp Empty R A) : ∃ a, m = .ret a := by
  cases m with
  | ret a => exact ⟨a, rfl⟩
  | perform o _ => exact nomatch o

/-- [TRAIT-DECL-PURE]: when every arm of an implementation is checked against the empty
row, any program that only calls that trait evaluates to a value and performs nothing. -/
theorem trait_call_performs_nothing {R : Empty → Type}
    (impl : (o : Op) → Comp Empty R (Res o)) (m : Comp Op Res A) :
    ∃ a, dischargeWith impl m = .ret a :=
  empty_row_is_pure _

/-- Pure arms are exactly a dictionary: discharging them is dictionary passing. -/
theorem pure_arms_are_a_dictionary (d : Evidence Op Res) (m : Comp Op Res A) :
    dischargeWith (Op2 := Op2) (Res2 := Res2) (fun o => .ret (d o)) m
      = .ret (discharge d m) := by
  induction m with
  | ret a => rfl
  | perform o c ih => simp [dischargeWith, Comp.bind, discharge, ih]

/-- The row of a caller that uses a trait (left) next to real effects (right). -/
abbrev SumRes (Res : Op → Type) (Res2 : Op2 → Type) : Op ⊕ Op2 → Type
  | .inl o => Res o
  | .inr o => Res2 o

/-- Discharge the trait and leave the caller's own effects alone. The result type says
the trait contributed nothing to the caller's row: only `Op2` remains. -/
def dischargeTrait (d : Evidence Op Res) :
    Comp (Op ⊕ Op2) (SumRes Res Res2) A → Comp Op2 Res2 A
  | .ret a => .ret a
  | .perform (.inl o) c => dischargeTrait d (c (d o))
  | .perform (.inr o) c => .perform o (fun x => dischargeTrait d (c x))

/-- Handle both at once: the trait by its dictionary, the effects by `h`. -/
def both (d : Evidence Op Res) (h : (o : Op2) → (Res2 o → B) → B) :
    (s : Op ⊕ Op2) → (SumRes Res Res2 s → B) → B
  | .inl o, k => k (d o)
  | .inr o, k => h o k

/-- [TRAIT-DECL-PURE], [TRAIT-COHERENCE-NO-LOCAL]: discharging a trait commutes with
every enclosing effect handler, including handlers that abort or resume many times.
No handler can observe, reorder or intercept a trait call. -/
theorem trait_discharge_commutes (d : Evidence Op Res)
    (h : (o : Op2) → (Res2 o → B) → B) (r : A → B)
    (m : Comp (Op ⊕ Op2) (SumRes Res Res2) A) :
    handle h r (dischargeTrait d m) = handle (both d h) r m := by
  induction m with
  | ret a => rfl
  | perform o c ih =>
    cases o with
    | inl o => simp [dischargeTrait, handle, both, ih]
    | inr o => simp [dischargeTrait, handle, both, ih]

end Purity

/-! ## 5. Elaboration to evidence passing preserves types and meaning [TRAIT-EVIDENCE-RECORD] -/

section Elaboration

/-- Types. `dict c` is the evidence record of the trait at `c`; `qual c t` is the
source type "`t`, given an implementation at `c`". -/
inductive Ty where
  | base : Nat → Ty
  | arrow : Ty → Ty → Ty
  | dict : Ty → Ty
  | qual : Ty → Ty → Ty

/-- A variable: a position in a context. -/
inductive Var : Ty → List Ty → Type where
  | here : {t : Ty} → {G : List Ty} → Var t (t :: G)
  | there : {t u : Ty} → {G : List Ty} → Var t G → Var t (u :: G)

/-- Type translation: a constraint becomes a function parameter holding evidence. -/
def tr : Ty → Ty
  | .base n => .base n
  | .arrow a b => .arrow (tr a) (tr b)
  | .dict c => .dict c
  | .qual c t => .arrow (.dict c) (tr t)

def Var.tr : {t : Ty} → {G : List Ty} → Var t G → Var (tr t) (G.map TraitSoundness.tr)
  | _, _, .here => .here
  | _, _, .there x => .there x.tr

variable (rule : Ty → List Ty → Prop) (sig : Ty → Ty)

/-- Constraint entailment: assumed by the enclosing definition, or by an implementation
whose `where` constraints are entailed. -/
inductive Entails (P : List Ty) : Ty → Type where
  | assume : {c : Ty} → Var c P → Entails P c
  | inst : {c : Ty} → (ps : List Ty) → rule c ps →
      ((p : Ty) → p ∈ ps → Entails P p) → Entails P c

/-- Source typing derivations, `P | G ⊢ e : t`, in the style of Jones's qualified types.
`op` has the qualified type; `qintro` and `qelim` are constraint abstraction and
application, which the user never writes. -/
inductive Src : List Ty → List Ty → Ty → Type where
  | var : {P G : List Ty} → {t : Ty} → Var t G → Src P G t
  | lam : {P G : List Ty} → {a b : Ty} → Src P (a :: G) b → Src P G (.arrow a b)
  | app : {P G : List Ty} → {a b : Ty} → Src P G (.arrow a b) → Src P G a → Src P G b
  | op : {P G : List Ty} → (c : Ty) → Src P G (.qual c (sig c))
  | qintro : {P G : List Ty} → {c t : Ty} → Src (c :: P) G t → Src P G (.qual c t)
  | qelim : {P G : List Ty} → {c t : Ty} → Src P G (.qual c t) → Entails rule P c → Src P G t

/-- Target typing derivations, `D ; G ⊢ e : t`: a lambda calculus with records and no
constraints. `D` holds evidence variables, `G` ordinary ones. -/
inductive Tm : List Ty → List Ty → Ty → Type where
  | var : {D G : List Ty} → {t : Ty} → Var t G → Tm D G t
  | lam : {D G : List Ty} → {a b : Ty} → Tm D (a :: G) b → Tm D G (.arrow a b)
  | app : {D G : List Ty} → {a b : Ty} → Tm D G (.arrow a b) → Tm D G a → Tm D G b
  | dvar : {D G : List Ty} → {c : Ty} → Var c D → Tm D G (.dict c)
  | dlam : {D G : List Ty} → {c t : Ty} → Tm (c :: D) G t → Tm D G (.arrow (.dict c) t)
  | proj : {D G : List Ty} → {c : Ty} → Tm D G (.dict c) → Tm D G (tr (sig c))
  | mk : {D G : List Ty} → {c : Ty} → (ps : List Ty) → rule c ps →
      ((p : Ty) → p ∈ ps → Tm D G (.dict p)) → Tm D G (.dict c)

/-- Evidence construction: the record the compiler builds for a solved constraint. -/
def evidence {P G : List Ty} : {c : Ty} → Entails rule P c → Tm rule sig P G (.dict c)
  | _, .assume x => .dvar x
  | _, .inst ps h f => .mk ps h (fun p hp => evidence (f p hp))

/-- **Elaboration preserves types.** The function maps every source derivation of
`P | G ⊢ e : t` to a target derivation of `P ; tr G ⊢ e' : tr t`. That Lean accepts
this total definition is the proof: an ill-typed output would not type-check. -/
def elaborate : {P G : List Ty} → {t : Ty} →
    Src rule sig P G t → Tm rule sig P (G.map tr) (tr t)
  | _, _, _, .var x => .var x.tr
  | _, _, _, .lam e => .lam (elaborate e)
  | _, _, _, .app f x => .app (elaborate f) (elaborate x)
  | _, _, _, .op _ => .dlam (.proj (.dvar .here))
  | _, _, _, .qintro e => .dlam (elaborate e)
  | _, _, _, .qelim e ev => .app (elaborate e) (evidence rule sig ev)

/-! ### Meaning -/

variable (Base : Nat → Type) (Dict : Ty → Type)

/-- The meaning of a target type. -/
def den : Ty → Type
  | .base n => Base n
  | .arrow a b => den a → den b
  | .dict c => Dict c
  | .qual c t => Dict c → den t

abbrev Env (G : List Ty) := (t : Ty) → Var t G → den Base Dict t
abbrev DEnv (D : List Ty) := (c : Ty) → Var c D → Dict c

def Env.cons {G : List Ty} {a : Ty} (v : den Base Dict a) (env : Env Base Dict G) :
    Env Base Dict (a :: G) := fun t x =>
  match x with
  | .here => v
  | .there y => env t y

def DEnv.cons {D : List Ty} {c : Ty} (v : Dict c) (denv : DEnv Dict D) :
    DEnv Dict (c :: D) := fun t x =>
  match x with
  | .here => v
  | .there y => denv t y

variable (projSem : (c : Ty) → Dict c → den Base Dict (tr (sig c)))
  (instSem : (c : Ty) → (ps : List Ty) → rule c ps → ((p : Ty) → p ∈ ps → Dict p) → Dict c)

/-- What the evidence-passing program computes. -/
def Tm.sem : {D G : List Ty} → {t : Ty} → Tm rule sig D G t →
    DEnv Dict D → Env Base Dict G → den Base Dict t
  | _, _, _, .var x, _, env => env _ x
  | _, _, _, .lam e, denv, env => fun v => e.sem denv (Env.cons Base Dict v env)
  | _, _, _, .app f x, denv, env => (f.sem denv env) (x.sem denv env)
  | _, _, _, .dvar x, denv, _ => denv _ x
  | _, _, _, .dlam e, denv, env => fun v => e.sem (DEnv.cons Dict v denv) env
  | _, _, _, .proj e, denv, env => projSem _ (e.sem denv env)
  | _, _, _, .mk ps h f, denv, env => instSem _ ps h (fun p hp => (f p hp).sem denv env)

/-- What a solved constraint means: the implementation it resolves to. -/
def Entails.sem {P : List Ty} : {c : Ty} → Entails rule P c → DEnv Dict P → Dict c
  | _, .assume x, denv => denv _ x
  | _, .inst ps h f, denv => instSem _ ps h (fun p hp => (f p hp).sem denv)

/-- What the source program means: an operation means the operation of whichever
implementation its constraint resolves to. No evidence terms are involved. -/
def Src.sem : {P G : List Ty} → {t : Ty} → Src rule sig P G t →
    DEnv Dict P → Env Base Dict (G.map tr) → den Base Dict (tr t)
  | _, _, _, .var x, _, env => env _ x.tr
  | _, _, _, .lam e, denv, env => fun v => e.sem denv (Env.cons Base Dict v env)
  | _, _, _, .app f x, denv, env => (f.sem denv env) (x.sem denv env)
  | _, _, _, .op c, _, _ => fun d => projSem c d
  | _, _, _, .qintro e, denv, env => fun v => e.sem (DEnv.cons Dict v denv) env
  | _, _, _, .qelim e ev, denv, env =>
      (e.sem denv env) (ev.sem rule Dict instSem denv)

theorem evidence_sem {P G : List Ty} {c : Ty} (ev : Entails rule P c)
    (denv : DEnv Dict P) (env : Env Base Dict G) :
    (evidence rule sig ev).sem rule sig Base Dict projSem instSem denv env
      = ev.sem rule Dict instSem denv := by
  induction ev with
  | assume x => rfl
  | inst ps h f ih => simp [evidence, Tm.sem, Entails.sem, ih]

/-- **Elaboration preserves meaning.** The evidence-passing program computes exactly
what the source program means, in every environment. -/
theorem elaborate_sem {P G : List Ty} {t : Ty} (e : Src rule sig P G t)
    (denv : DEnv Dict P) (env : Env Base Dict (G.map tr)) :
    (elaborate rule sig e).sem rule sig Base Dict projSem instSem denv env
      = e.sem rule sig Base Dict projSem instSem denv env := by
  induction e with
  | var x => rfl
  | lam e ih => simp [elaborate, Tm.sem, Src.sem, ih]
  | app f x ihf ihx => simp [elaborate, Tm.sem, Src.sem, ihf, ihx]
  | op c => rfl
  | qintro e ih => simp [elaborate, Tm.sem, Src.sem, ih]
  | qelim e ev ih => simp [elaborate, Tm.sem, Src.sem, ih, evidence_sem]

end Elaboration

/-! ## 6. The hole is deterministic [TRAIT-CONTAINER-HOLE] -/

section Hole
variable {T : Type}

/-- A generic type with one hole: `Result<_, E>` is head `Result`, hole 0, rest `[E]`. -/
structure Holed (T : Type) where
  head : Nat
  hole : Nat
  rest : List T

def insertAt : Nat → T → List T → List T
  | 0, a, xs => a :: xs
  | _ + 1, a, [] => [a]
  | n + 1, a, x :: xs => x :: insertAt n a xs

/-- Filling the hole: `F<A>`, as a head and its full argument list. -/
def Holed.fill (f : Holed T) (a : T) : Nat × List T := (f.head, insertAt f.hole a f.rest)

theorem insertAt_inj : ∀ (i : Nat) (a b : T) (xs ys : List T),
    i ≤ xs.length → i ≤ ys.length → insertAt i a xs = insertAt i b ys → a = b ∧ xs = ys
  | 0, a, b, xs, ys, _, _, h => by
    injection h with h1 h2; exact ⟨h1, h2⟩
  | i + 1, a, b, [], ys, hx, _, _ => absurd hx (Nat.not_succ_le_zero i)
  | i + 1, a, b, _ :: _, [], _, hy, _ => absurd hy (Nat.not_succ_le_zero i)
  | i + 1, a, b, x :: xs, y :: ys, hx, hy, h => by
    injection h with hhead htail
    have ih := insertAt_inj i a b xs ys (Nat.le_of_succ_le_succ hx) (Nat.le_of_succ_le_succ hy) htail
    exact ⟨ih.1, by rw [hhead, ih.2]⟩

/-- [TRAIT-CONTAINER-HOLE]: `impl c i` says the trait is implemented for head `c` with
the hole at position `i`. When a head has at most one hole position, the equation
`F<A> = C<args>` has at most one solution: `F` and `A` are both determined. -/
theorem hole_deterministic (impl : Nat → Nat → Prop)
    (one_hole_per_head : ∀ c i j, impl c i → impl c j → i = j)
    (f g : Holed T) (a b : T)
    (hf : f.hole ≤ f.rest.length) (hg : g.hole ≤ g.rest.length)
    (implf : impl f.head f.hole) (implg : impl g.head g.hole)
    (same : f.fill a = g.fill b) : f = g ∧ a = b := by
  cases f with
  | mk fh fi fr =>
    cases g with
    | mk gh gi gr =>
      simp [Holed.fill] at same
      obtain ⟨hh, hargs⟩ := same
      subst hh
      have hi := one_hole_per_head _ _ _ implf implg
      simp at hi
      subst hi
      have := insertAt_inj _ a b fr gr hf hg hargs
      exact ⟨by rw [this.2], this.1⟩

/-- Two type arguments for the example below. -/
inductive Arg where
  | int
  | string

/-- Without that rule the equation really is ambiguous, which is why an unconstrained
`F<A> = Result<int, string>` is an error and not a guess: both `Result<_, string>` with
`int` and `Result<int, _>` with `string` solve it. -/
theorem hole_ambiguous_without_rule :
    ∃ (f g : Holed Arg) (a b : Arg), f.fill a = g.fill b ∧ f ≠ g ∧ a ≠ b :=
  ⟨⟨0, 0, [.string]⟩, ⟨0, 1, [.int]⟩, .int, .string, rfl,
    (by intro h; cases h), (by intro h; cases h)⟩

end Hole

end TraitSoundness
