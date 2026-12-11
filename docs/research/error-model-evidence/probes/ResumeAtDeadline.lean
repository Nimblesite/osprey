import FiberDeadline

open FiberDeadline

-- [ERR-MODEL-SEVEN-DEADLINE] One saved continuation, one step of budget.
example : FiberStep 1 0 10 ⟨9, .running true 1, 1⟩ ⟨9, .running true 0, 0⟩ :=
  .resume (.inr (by decide))

theorem resume_at_expiry_rejected :
    ¬ FiberStep 1 0 10 ⟨10, .running true 1, 1⟩ ⟨10, .running true 0, 0⟩ := by
  intro step
  have frozen := expired_copies_frozen step (by decide) rfl (fun h => h)
  cases frozen

-- Expiry starts cleanup with every saved copy still owned by the fiber.
example (copies : Nat) :
    FiberStep 1 0 10 ⟨10, .running true 1, copies⟩ ⟨10, .cleaning .deadlineExceeded 0, copies⟩ :=
  expired_can_cancel (by decide)

example (copies : Nat) :
    FiberStep 1 0 10 ⟨10, .cleaning .deadlineExceeded 0, copies + 1⟩ ⟨10, .cleaning .deadlineExceeded 0, copies⟩ :=
  .drop

example : FiberStep 1 0 10 ⟨10, .cleaning .deadlineExceeded 0, 0⟩ ⟨10, .done .deadlineExceeded, 0⟩ :=
  .finish

#print axioms resume_at_expiry_rejected

-- The return decision is taken before cleanup. Crossing the deadline during
-- cleanup leaves an already accepted return intact.
example : Run 1 0 10 ⟨9, .running true 0, 0⟩ 2 ⟨10, .done .returned, 0⟩ :=
  .fiber (.ret (.inr (by decide)) (by decide))
    (.tick (.tick (by decide)) (.fiber .finish .stop))

example : ¬ FiberStep 1 0 10 ⟨10, .running true 0, 0⟩ ⟨10, .cleaning .returned 0, 0⟩ :=
  expired_return_rejected (by decide)

example : Run 1 0 10 ⟨10, .running true 0, 0⟩ 2 ⟨10, .done .deadlineExceeded, 0⟩ :=
  .fiber (expired_can_cancel (by decide)) (.fiber .finish .stop)

-- The very same clock reading cannot expire an ordinary, untimed fiber.
example : FiberStep 1 0 10 ⟨10, .running false 1, 1⟩ ⟨10, .running false 0, 0⟩ :=
  .resume (.inl rfl)

example : ¬ FiberStep 1 0 10 ⟨10, .running false 0, 0⟩ ⟨10, .cleaning .deadlineExceeded 0, 0⟩ :=
  untimed_cannot_expire
