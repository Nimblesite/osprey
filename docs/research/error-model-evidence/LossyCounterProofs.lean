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
