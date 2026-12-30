import Shipped
inductive Few | mk (value : Nat) (low : value < 9) | none
def Few.get : Few → Nat | .mk v _ => v | .none => 0
theorem by_type (p : Few) : p.get ≤ capped p.get := by
  cases p with
  | mk v h => simp only [Few.get, capped]; split <;> omega
  | none => simp [Few.get, capped]
