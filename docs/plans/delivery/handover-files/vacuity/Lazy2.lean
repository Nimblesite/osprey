import Int64Facts
open Int64Facts
/- fits_header with `counted` and `frees` that always say no; first_failing_lane_wins with a word that needs 33 bits -/
def dup (rc : Int64) : Int64 := if rc <= 0 then rc else if rc == 2147483647 then -1 else rc + 1
def drop (rc : Int64) : Int64 := if rc <= 0 then rc else rc - 1
def counted (_ : Int64) := false
def frees (_ : Int64) := false
-- the shipped theorem's first four parts are about dup and drop; what mentions counted and frees becomes free
example (rc : Int64) (shipped : drop (dup rc) = rc ∨ (rc = 2147483647 ∧ drop (dup rc) = dup rc)) :
  frees (dup rc) = false ∧ (drop (dup rc) = rc ∨ (rc = 2147483647 ∧ counted (dup rc) = false ∧ drop (dup rc) = dup rc)) ∧
  ((counted (drop rc) = true ∧ dup (drop rc) = rc) ∨ counted (drop rc) = false) := by
  refine ⟨rfl, ?_, .inr rfl⟩
  rcases shipped with h | ⟨a, b⟩
  · exact .inl h
  · exact .inr ⟨a, rfl, b⟩
def word (lane kind : Int64) : Int64 := lane * 8 + kind
#eval ((word 1073741822 1).toInt, (word 1073741822 1).toInt % 4294967296, (word 7 1).toInt)
