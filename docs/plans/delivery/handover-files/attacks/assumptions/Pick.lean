import Shipped
inductive Pick | five | seven
def Pick.value : Pick → Nat | .five => 5 | .seven => 7
theorem by_name (p : Pick) : double p.value = 2 * p.value := by cases p <;> rfl
