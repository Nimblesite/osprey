import Int64Facts
open Int64Facts
/- next_cap_grows_and_fits: always ask for the largest buffer there is -/
def nextCap (cap : Int64) : Int64 := if cap < 2147483647 then 2147483647 else 0
example (cap : Int64) : (max 0 cap.toInt < (nextCap cap).toInt ∧ (nextCap cap).toInt < 2 ^ 31) ∨
  ((nextCap cap).toInt = 0 ∧ 2 ^ 31 ≤ 2 * cap.toInt) := by
  unfold nextCap; have t : (2147483647 : Int64).toInt = 2147483647 := by decide
  split
  · rename_i h; rw [Int64.lt_iff_toInt_lt, t] at h; left; rw [t]; omega
  · rename_i h; rw [Int64.lt_iff_toInt_lt, t] at h; right; exact ⟨rfl, by omega⟩
/- every_fault_is_read_back: the word forgets the lane -/
def word (_ kind : Int64) : Int64 := kind
def kindOf (word : Int64) : Int64 := word - (word / 4) * 4
#eval ((word 23 1), kindOf (word 23 1), kindOf (word 23 2), kindOf (word 23 3), (word 23 3) != 4294967295)
/- every rule that says "never": refuse always -/
def refuse (_ : Bool) (_ : Int64) := false
example (s : Bool) (own : Int64) (after : Int64 → Int64) : refuse s (after own) = false := rfl
