import arc_count

/-!
  What the ARC count decisions of `src/toolchain/compiler/runtime/arc_count.lean`, the file the runtime's C is
  generated from, answer for every count.

  Not proved here: the C that loads and stores the count, the reclaim, the registry and the lock; the generator
  that writes the C (`osprey-lean/tests/c_target.rs` compares it with Lean's meaning on chosen inputs).
-/

namespace runtime.ArcCountProofs
open runtime.ArcCount

private theorem narrows (y : Int64) (low : -2147483648 ≤ y.toInt) (high : y.toInt < 2147483648) :
    y.toInt32.toInt64 = y := by
  rw [← Int64.toInt_inj, Int32.toInt_toInt64, Int64.toInt_toInt32, Int.bmod_eq_of_le] <;> omega

/-- A 32-bit header count stays inside 32 bits after retain or drop, retaining then dropping restores it
    (or pins it immortal at the 32-bit ceiling), dropping then retaining restores any multi-owner count,
    and a freshly retained block is never freed on the next drop.

    Given fits: src/toolchain/compiler/runtime/memory_arc.c#arc_hold (`arc_hold` and `arc_let_go` widen `int32_t *rc` to `int64_t` before calling `osp_count_dup` and `osp_count_drop`)
    If this is false: a count is cut short when it is stored or retain and release disagree, so a block can be
    freed while part of the program still uses it, or never be freed. -/
theorem fits_header (rc : Int64) (fits : rc.toInt32.toInt64 = rc) :
    (dup rc).toInt32.toInt64 = dup rc ∧
    (drop rc).toInt32.toInt64 = drop rc ∧
    frees (dup rc) = false ∧
    (drop (dup rc) = rc ∨ (rc = 2147483647 ∧ counted (dup rc) = false ∧ drop (dup rc) = dup rc)) ∧
    ((counted (drop rc) = true ∧ dup (drop rc) = rc) ∨ counted (drop rc) = false) := by
  have l := Int32.le_toInt rc.toInt32
  have h := Int32.toInt_lt rc.toInt32
  have w : rc.toInt = rc.toInt32.toInt := by
    simpa [Int32.toInt_toInt64] using congrArg Int64.toInt fits.symm
  have z : (0 : Int64).toInt = 0 := by decide
  have o : (1 : Int64).toInt = 1 := by decide
  have step_add (h1 : 0 < rc.toInt) (h2 : rc.toInt < 2147483647) : (rc + 1).toInt = rc.toInt + 1 := by
    rw [Int64.toInt_add, o, Int.bmod_eq_of_le] <;> omega
  have step_sub (h1 : 0 < rc.toInt) : (rc - 1).toInt = rc.toInt - 1 := by
    rw [Int64.toInt_sub, o, Int.bmod_eq_of_le] <;> omega
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · unfold dup
    split
    · exact narrows _ (by omega) (by omega)
    split
    · decide
    rename_i pos top
    rw [Int64.le_iff_toInt_le] at pos
    have m : rc.toInt ≠ 2147483647 := by
      intro e; apply top; rw [beq_iff_eq, ← Int64.toInt_inj, e]; decide
    have sum := step_add (by omega) (by omega)
    exact narrows _ (by omega) (by omega)
  · unfold drop
    split
    · exact narrows _ (by omega) (by omega)
    rename_i pos
    rw [Int64.le_iff_toInt_le] at pos
    have less := step_sub (by omega)
    exact narrows _ (by omega) (by omega)
  · unfold dup
    split
    · rename_i nonpos
      rw [Int64.le_iff_toInt_le] at nonpos
      simp only [frees, beq_eq_false_iff_ne]
      intro eq; rw [eq] at nonpos; omega
    split
    · decide
    rename_i pos top
    rw [Int64.le_iff_toInt_le] at pos
    have m : rc.toInt ≠ 2147483647 := by
      intro e; apply top; rw [beq_iff_eq, ← Int64.toInt_inj, e]; decide
    have sum := step_add (by omega) (by omega)
    simp only [frees, beq_eq_false_iff_ne]
    intro eq; have := congrArg Int64.toInt eq; omega
  · unfold dup
    split
    · rename_i nonpos
      left; simp [drop, nonpos]
    split
    · rename_i pos top
      right
      have eq : rc = 2147483647 := by simpa [beq_iff_eq] using top
      exact ⟨eq, by decide, by decide⟩
    rename_i pos top
    left
    rw [Int64.le_iff_toInt_le] at pos
    have m : rc.toInt ≠ 2147483647 := by
      intro e; apply top; rw [beq_iff_eq, ← Int64.toInt_inj, e]; decide
    have sum := step_add (by omega) (by omega)
    have gt0 : ¬ rc + 1 ≤ 0 := by rw [Int64.le_iff_toInt_le]; omega
    simp only [drop, gt0, ↓reduceIte, Int64.add_sub_cancel]
  · unfold drop
    split
    · rename_i nonpos
      right
      rw [Int64.le_iff_toInt_le] at nonpos
      simp [counted, Int64.lt_iff_toInt_lt]; omega
    rename_i pos
    rw [Int64.le_iff_toInt_le] at pos
    have less := step_sub (by omega)
    by_cases one : rc.toInt = 1
    · right
      simp only [counted, decide_eq_false_iff_not, Int64.lt_iff_toInt_lt, less, z]; omega
    · left
      have c : counted (rc - 1) = true := by
        simp only [counted, decide_eq_true_eq, Int64.lt_iff_toInt_lt, less, z]; omega
      have gt0 : ¬ rc - 1 ≤ 0 := by rw [Int64.le_iff_toInt_le, less, z]; omega
      have notTop : ¬ ((rc - 1 == 2147483647) = true) := by
        rw [beq_iff_eq]; intro e; have := congrArg Int64.toInt e
        have top : (2147483647 : Int64).toInt = 2147483647 := by decide
        omega
      refine ⟨c, ?_⟩
      unfold dup
      rw [if_neg gt0, if_neg notTop]
      apply Int64.toInt_inj.mp
      rw [Int64.toInt_add, less, o, Int.bmod_eq_of_le] <;> omega

/-- A drop reclaims the block exactly when it was counted before the drop and is no longer counted after it.

    If this is false: a block is reclaimed while another owner still holds it, or is leaked when the last owner drops it. -/
theorem frees_iff_drop_empties (rc : Int64) :
    frees rc = true ↔ counted rc = true ∧ counted (drop rc) = false := by
  have z : (0 : Int64).toInt = 0 := by decide
  have o : (1 : Int64).toInt = 1 := by decide
  have lo := Int64.le_toInt rc
  have hi := Int64.toInt_lt rc
  unfold frees counted drop
  by_cases nonpos : rc ≤ 0
  · rw [if_pos nonpos]
    rw [Int64.le_iff_toInt_le] at nonpos
    simp only [beq_iff_eq, decide_eq_true_eq, decide_eq_false_iff_not, Int64.lt_iff_toInt_lt, z]
    constructor
    · intro eq; rw [eq] at nonpos; omega
    · intro h; omega
  · rw [if_neg nonpos]
    rw [Int64.le_iff_toInt_le] at nonpos
    have less : (rc - 1).toInt = rc.toInt - 1 := by
      rw [Int64.toInt_sub, o, Int.bmod_eq_of_le] <;> omega
    simp only [beq_iff_eq, decide_eq_true_eq, decide_eq_false_iff_not, Int64.lt_iff_toInt_lt, z, less]
    constructor
    · intro eq; subst eq; omega
    · intro ⟨h1, h2⟩; apply Int64.toInt_inj.mp; omega

end runtime.ArcCountProofs
