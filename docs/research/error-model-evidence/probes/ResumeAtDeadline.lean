import FiberDeadline

open FiberDeadline

/-- At the deadline, one remaining step lets a saved continuation resume. -/
theorem resume_at_expiry (d : Nat) :
    FiberStep 1 0 d ⟨d, .running true 1, 1⟩ ⟨d, .running true 0, 0⟩ :=
  FiberStep.resume

#print axioms resume_at_expiry
