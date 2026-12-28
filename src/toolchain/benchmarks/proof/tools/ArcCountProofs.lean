/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import arc_count
import Reuse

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

/-- [MEM-REUSE-RULE] [MEM-REUSE-SAFETY] How the reuse rule sits beside the count rules, for every count, layout word and
    size. Whoever may write a block in place is the owner whose release `frees` would reclaim it for, so keeping the block
    takes it from nobody; and a block that `dup` has just given another owner may never be written, whatever its count
    was before: parked, immortal, at the largest count or anywhere between. The last owner always gets its block back
    for a value of the same layout word and size, and nobody gets a block of another layout word or another size.
    Given header: src/toolchain/compiler/runtime/memory_arc_reuse.h#arc_reusable (it widens the header's `int32_t rc` and `uint32_t size` to `int64_t` and passes `h->meta` before calling `osp_count_reusable`)
    If this is false: a value that a second owner still holds is overwritten under it, or a block is kept by a caller
    whose release would not have been its last; or a sole owner's update copies; or a value is written into a block
    too small for it, or one whose layout word marks other children. -/
theorem reuse_is_the_last_owners (rc layout size wantedLayout wantedSize : Int64) :
    (reusable rc layout size wantedLayout wantedSize = true → frees rc = true ∧ counted rc = true) ∧
    reusable (dup rc) layout size wantedLayout wantedSize = false ∧
    reusable rc layout size layout size = frees rc ∧
    (reusable rc layout size wantedLayout wantedSize = true → layout = wantedLayout ∧ size = wantedSize) := by
  have o : (1 : Int64).toInt = 1 := by decide
  have z : (0 : Int64).toInt = 0 := by decide
  have t : (2147483647 : Int64).toInt = 2147483647 := by decide
  have least : (-1 : Int64).toInt = -1 := by decide
  have sole : ∀ c : Int64, reusable c layout size wantedLayout wantedSize = true → c.toInt = 1 := by
    intro c h
    unfold reusable at h
    rw [Bool.and_eq_true, Bool.and_eq_true, beq_iff_eq, ← Int64.toInt_inj, o] at h
    exact h.1.1
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro h
    have one := sole rc h
    refine ⟨?_, ?_⟩
    · unfold frees; rw [beq_iff_eq, ← Int64.toInt_inj, o]; exact one
    · unfold counted; rw [decide_eq_true_iff, Int64.lt_iff_toInt_lt, z]; omega
  · have shared : (dup rc).toInt ≠ 1 := by
      rw [← o, Ne, Int64.toInt_inj]
      unfold dup
      split
      · intro h; subst h; contradiction
      split
      · decide
      · intro h
        have zero : rc = 0 := by
          have back := congrArg (· - 1) h
          simpa using back
        subst zero; contradiction
    cases h : reusable (dup rc) layout size wantedLayout wantedSize
    · rfl
    · exact absurd (sole (dup rc) h) shared
  · unfold reusable frees; simp
  · intro h
    unfold reusable at h
    rw [Bool.and_eq_true, Bool.and_eq_true, beq_iff_eq, beq_iff_eq, beq_iff_eq] at h
    exact ⟨h.1.2, h.2⟩

private theorem same_number (a b : Nat) (small : a < 2 ^ 63) (fits : b < 2 ^ 63) :
    (Int64.ofNat a == Int64.ofNat b) = Nat.beq a b := by
  rw [Bool.eq_iff_iff, beq_iff_eq, Nat.beq_eq, ← Int64.toInt_inj,
    Int64.toInt_ofNat_of_lt small, Int64.toInt_ofNat_of_lt fits]
  exact Int.ofNat_inj

/-- [MEM-REUSE-RULE] The model that the theorems about emitted code run on (`LlvmSubset.reuseVal`, by
    `LlvmSubset.reusesBlock`) hands a block back exactly when `reusable` does, the rule the runtime's C is generated from:
    for every count, layout word and size below 2^63, which is every one a block's header and the model's ledger can hold.

    Not proved here: that `osp_reuse` in C calls the generated rule with the header's own numbers (the runtime table
    compares the two on scripted calls), and the model's two other conditions, a heap block that is not immortal. -/
theorem model_reuses_as_the_rule (rc layout size wantedLayout wantedSize : Nat)
    (count : rc < 2 ^ 63) (shape : layout < 2 ^ 63) (bytes : size < 2 ^ 63)
    (wantedShape : wantedLayout < 2 ^ 63) (wantedBytes : wantedSize < 2 ^ 63) :
    LlvmSubset.reusesBlock rc layout size wantedLayout wantedSize =
      reusable (Int64.ofNat rc) (Int64.ofNat layout) (Int64.ofNat size)
        (Int64.ofNat wantedLayout) (Int64.ofNat wantedSize) := by
  unfold LlvmSubset.reusesBlock reusable
  rw [← same_number rc 1 count (by omega), ← same_number layout wantedLayout shape wantedShape,
    ← same_number size wantedSize bytes wantedBytes]
  rfl

end runtime.ArcCountProofs
