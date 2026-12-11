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
