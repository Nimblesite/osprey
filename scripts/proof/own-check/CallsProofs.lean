-- Used by own-check.test.sh, to test the tool. It proves nothing about Osprey.
import calls
open demo.Calls
theorem paused (s : State) (free : s.open' = 0) (calls : List (Op × Int)) (inside : 0 < opened calls) (now : Int) :
    ends (calls.foldl (fun s call => step s call.1) s) now = false := by
  have counts : ∀ (calls : List (Op × Int)) (s : State),
      (calls.foldl (fun s call => step s call.1) s).open' = s.open' + opened calls := by
    intro calls
    induction calls with
    | nil => intro s; simp [opened]
    | cons call rest ih => intro s; obtain ⟨_ | _, _⟩ := call <;> rw [List.foldl_cons, ih] <;> simp only [step, opened] <;> omega
  have : (calls.foldl (fun s call => step s call.1) s).open' ≠ 0 := by rw [counts]; omega
  simp [ends, this]
