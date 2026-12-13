inductive R (T E : Type) where
  | success (value : T)
  | error (message : E)

def guardedBoundary (r : R Int String) : Int :=
  match r with
  | .success code => code
  | .error _ => 70

/-- NeonFx's "honest boundary" collapses a failure onto a legitimate success. -/
theorem guarded_collapses (e : String) :
    guardedBoundary (.error e) = guardedBoundary (.success 70) := rfl

/-- Any eliminator `R T E → T` whose success arm is the identity collapses
    every failure onto some success: the caller cannot tell them apart. -/
theorem identity_eliminator_always_collapses {T E : Type} (f : R T E → T)
    (hid : ∀ v, f (.success v) = v) (e : E) :
    ∃ v, f (.error e) = f (.success v) := ⟨f (.error e), (hid _).symm⟩

#print axioms guarded_collapses
#print axioms identity_eliminator_always_collapses

/-- The identity-only rule is bypassable: an eliminator whose success arm is NOT
    the identity (so the identity-shape rule leaves it unmarked) still collapses. -/
def quiet (r : R Int String) : Int :=
  match r with
  | .success v => v + 1
  | .error _ => 0

theorem nonidentity_eliminator_still_collapses (e : String) :
    quiet (.error e) = quiet (.success (-1)) := rfl

/-- The sound exemption: when the two arms are headed by different constructors,
    no failure is ever mapped onto a success, whatever the arms compute. -/
theorem distinct_constructors_never_collapse {T E A B : Type}
    (g : T → A) (h : E → B) (v : T) (e : E) :
    (match (R.success v : R T E) with
      | .success x => (Sum.inl (g x) : Sum A B)
      | .error y => Sum.inr (h y)) ≠
    (match (R.error e : R T E) with
      | .success x => (Sum.inl (g x) : Sum A B)
      | .error y => Sum.inr (h y)) := by
  intro hEq; cases hEq

#print axioms nonidentity_eliminator_still_collapses
#print axioms distinct_constructors_never_collapse

/-! ## Draft 7 rule 5: an effect's identity is its declaration, not its name -/

/-- An effect is identified by the declaration that introduced it (here its
declaring module) together with its name. -/
structure EffectId where
  decl : Nat
  name : String
  deriving DecidableEq

/-- Innermost-first handler stack: each entry is the effect it handles and its
activation. `route` returns the activation that catches a perform of `e`. -/
def route (e : EffectId) : List (EffectId × Nat) → Option Nat
  | [] => none
  | (h, act) :: rest => if h = e then some act else route e rest

/-- A handler for another declaration with the SAME NAME never catches the
perform: it is skipped and the perform is routed as if it were not there. -/
theorem same_name_other_declaration_never_captures
    (name : String) (declA declB act : Nat) (hne : declB ≠ declA)
    (outer : List (EffectId × Nat)) :
    route ⟨declA, name⟩ ((⟨declB, name⟩, act) :: outer) = route ⟨declA, name⟩ outer := by
  have h : (⟨declB, name⟩ : EffectId) ≠ ⟨declA, name⟩ := by
    intro heq; exact hne (congrArg EffectId.decl heq)
  simp [route, h]

/-- With only library B's handler installed, library A's perform is unhandled,
so the program is rejected instead of B silently answering A's failure. -/
theorem other_library_handler_leaves_it_unhandled
    (name : String) (declA declB act : Nat) (hne : declB ≠ declA) :
    route ⟨declA, name⟩ [(⟨declB, name⟩, act)] = none := by
  rw [same_name_other_declaration_never_captures name declA declB act hne]; rfl

#print axioms same_name_other_declaration_never_captures
#print axioms other_library_handler_leaves_it_unhandled

/-! ## Multishot continuations and `finally`

A trace is the list of resource events a run performs. A `many` arm that resumes
twice runs the captured continuation `k` once per answer. The cleanup of a
`finally` region is one `release`. If the region lies inside the captured
continuation, the cleanup is part of `k`; if the whole `many` handler lies
inside the region, the cleanup follows both resumptions. -/

inductive Ev where
  | acquire
  | answer (value : Nat)
  | release
  deriving DecidableEq

def releases (t : List Ev) : Nat := t.count Ev.release

def resumeTwice {α : Type} (k : Bool → List α) : List α := k true ++ k false

/-- Signed 64-bit checked increment on the nonnegative inputs of `amounts`. -/
def checkedCentsIncrement (cents : Nat) : R Nat String :=
  if Nat.ble (cents + 1) 9223372036854775807 then .success (cents + 1)
  else .error "integer overflow"

theorem multishot_amounts_output :
    resumeTwice (fun pick => [checkedCentsIncrement (if pick then 9223372036854775807 else 499)]) =
      [.error "integer overflow", .success 500] := rfl

/-- A continuation that spans a `finally` region releases twice for one entry,
whatever the rest of the branch does. -/
theorem many_spanning_finally_releases_twice (rest : Bool → List Ev)
    (clean : ∀ b, releases (rest b) = 0) :
    releases (resumeTwice (fun b => rest b ++ [Ev.release])) = 2 := by
  simp [releases, resumeTwice, List.count_append] at *
  simp [clean]

/-- With the `many` handler inside the `finally` region the cleanup runs once. -/
theorem many_inside_finally_releases_once (rest : Bool → List Ev)
    (clean : ∀ b, releases (rest b) = 0) :
    releases (resumeTwice rest ++ [Ev.release]) = 1 := by
  simp [releases, resumeTwice, List.count_append] at *
  simp [clean]

/-- The session example opens before capture and closes after both answers. -/
def quoteSessionTrace : List Ev :=
  [.acquire] ++ resumeTwice (fun pick => [.answer (if pick then 1 else 2)]) ++ [.release]

theorem multishot_session_exact_trace :
    quoteSessionTrace = [.acquire, .answer 1, .answer 2, .release] := rfl

theorem multishot_session_output :
    (quoteSessionTrace.filterMap (fun
      | .answer n => some n
      | _ => none)).sum = 3 ∧
    quoteSessionTrace.count .acquire = 1 ∧ releases quoteSessionTrace = 1 :=
  ⟨rfl, rfl, rfl⟩

#print axioms many_spanning_finally_releases_twice
#print axioms many_inside_finally_releases_once
#print axioms multishot_session_exact_trace
#print axioms multishot_session_output
#print axioms multishot_amounts_output
