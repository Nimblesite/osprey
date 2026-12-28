/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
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

/-- The largest count that a 32-bit header holds. -/
def largest : Int := 2 ^ 31 - 1

/-- What retain and release make of every count that a 32-bit header can hold, as whole numbers. A block that is parked (0)
    or immortal (below 0) keeps its count, and nothing ever frees it. Any other has that many owners: one more after a
    retain, one fewer after a release, and the release of the one that was alone frees it. No header holds one more than the
    largest count, so there a retain makes the block immortal. Both answers fit the header again, so storing one cuts nothing.
    Given header: src/toolchain/compiler/runtime/memory_arc.c#arc_hold (`arc_hold` and `arc_let_go` widen `int32_t *rc` to `int64_t` before calling `osp_count_dup` and `osp_count_drop`)
    If this is false: a count is cut short when it is stored, or retain and release disagree, so a block is freed while part
    of the program still uses it, or is never freed. -/
theorem owners_are_counted (rc : Int64) (header : rc.toInt32.toInt64 = rc) :
    (counted rc = true ↔ 0 < rc.toInt) ∧ (frees rc = true ↔ rc.toInt = 1) ∧
    (dup rc).toInt = (if rc.toInt = largest then -1 else if 0 < rc.toInt then rc.toInt + 1 else rc.toInt) ∧
    (drop rc).toInt = (if 0 < rc.toInt then rc.toInt - 1 else rc.toInt) ∧
    (dup rc).toInt32.toInt64 = dup rc ∧ (drop rc).toInt32.toInt64 = drop rc := by
  have l := Int32.le_toInt rc.toInt32
  have h := Int32.toInt_lt rc.toInt32
  have w : rc.toInt = rc.toInt32.toInt := by
    simpa [Int32.toInt_toInt64] using congrArg Int64.toInt header.symm
  have z : (0 : Int64).toInt = 0 := by decide
  have o : (1 : Int64).toInt = 1 := by decide
  have t : (2147483647 : Int64).toInt = 2147483647 := by decide
  have least : (-1 : Int64).toInt = -1 := by decide
  have more : (dup rc).toInt = (if rc.toInt = largest then -1 else if 0 < rc.toInt then rc.toInt + 1 else rc.toInt) := by
    unfold dup largest
    simp only [Int64.le_iff_toInt_le, beq_iff_eq, ← Int64.toInt_inj, z, t]
    split
    · rw [if_neg (by omega), if_neg (by omega)]
    split
    · rw [if_pos (by omega), least]
    · rw [if_neg (by omega), if_pos (by omega), Int64.toInt_add, o, Int.bmod_eq_of_le] <;> omega
  have less : (drop rc).toInt = (if 0 < rc.toInt then rc.toInt - 1 else rc.toInt) := by
    unfold drop
    simp only [Int64.le_iff_toInt_le, z]
    split
    · rw [if_neg (by omega)]
    · rw [if_pos (by omega), Int64.toInt_sub, o, Int.bmod_eq_of_le] <;> omega
  refine ⟨?_, ?_, more, less, narrows _ ?_ ?_, narrows _ ?_ ?_⟩
  · unfold counted; rw [decide_eq_true_iff, Int64.lt_iff_toInt_lt, z]
  · unfold frees; rw [beq_iff_eq, ← Int64.toInt_inj, o]
  all_goals first | rw [more] | rw [less]
  all_goals unfold largest at *
  all_goals (repeat' split) <;> omega

/-- [MEM-REUSE-RULE] [MEM-REUSE-SAFETY] A block is written in place exactly when its header says three things: it has
    one owner, its layout word is the one the new value needs, and so is its size. With one owner, the caller that asks
    is that owner, so no other part of the program can read the write; and that owner's release is the one `frees`
    reclaims the block for, so keeping the block instead loses nothing and frees nothing twice. A block that is parked
    (0), immortal (below 0) or has a second owner is never written.
    Given header: src/toolchain/compiler/runtime/memory_arc_reuse.h#arc_reusable (it widens the header's `int32_t rc` and `uint32_t size` to `int64_t` and passes `h->meta` before calling `osp_count_reusable`)
    If this is false: a value that another owner still holds is overwritten, or a block of another shape is taken
    for the new value and its children are released by the wrong layout. -/
theorem reused_only_by_its_one_owner (rc layout size wantedLayout wantedSize : Int64) :
    (reusable rc layout size wantedLayout wantedSize = true ↔
      rc.toInt = 1 ∧ layout = wantedLayout ∧ size = wantedSize) ∧
    (reusable rc layout size wantedLayout wantedSize = true → frees rc = true ∧ counted rc = true) ∧
    (rc.toInt ≠ 1 → reusable rc layout size wantedLayout wantedSize = false) := by
  have o : (1 : Int64).toInt = 1 := by decide
  have z : (0 : Int64).toInt = 0 := by decide
  have one : (rc == 1) = true ↔ rc.toInt = 1 := by rw [beq_iff_eq, ← Int64.toInt_inj, o]
  have iff : reusable rc layout size wantedLayout wantedSize = true ↔
      rc.toInt = 1 ∧ layout = wantedLayout ∧ size = wantedSize := by
    unfold reusable
    rw [Bool.and_eq_true, Bool.and_eq_true, one, beq_iff_eq, beq_iff_eq, and_assoc]
  refine ⟨iff, ?_, ?_⟩
  · intro h
    have sole := (iff.mp h).1
    refine ⟨?_, ?_⟩
    · unfold frees; exact one.mpr sole
    · unfold counted; rw [decide_eq_true_iff, Int64.lt_iff_toInt_lt, z]; omega
  · intro shared
    cases h : reusable rc layout size wantedLayout wantedSize
    · rfl
    · exact absurd (iff.mp h).1 shared

end runtime.ArcCountProofs
