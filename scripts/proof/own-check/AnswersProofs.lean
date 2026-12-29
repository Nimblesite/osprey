-- Used by own-check.test.sh, to test the tool. It proves nothing about Osprey.
import answers
open demo.Answers LlvmSubset
theorem inside (i size : Int) (some : 0 ≤ size) : ∃ v : Int, bound i size = .ok (.int v) ∧ 0 ≤ v ∧ v ≤ size := by
  refine ⟨max 0 (min i size), ?_, by omega, by omega⟩
  rw [bound, if_neg (by omega)]
theorem onlyLast (count : Int) : (∃ left, last count = .ok (true, left)) ↔ count = 1 := by simp [last]
