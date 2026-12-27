import arc_count

/-!
  What the ARC count decisions of `src/toolchain/compiler/runtime/arc_count.lean`, the file the runtime's C is
  generated from, do over every sequence of retains and drops of one block. Up to `2147483647` owners the block
  is reclaimed at exactly the last drop. One owner more and it is pinned: never reclaimed, so never early.

  THEY DO NOT COVER THE C THAT CALLS THE DECISIONS: `real` is this file's own account of that order, and
  changing the C leaves every theorem here passing. Not proved here: the C that loads and stores the count, the reclaim, the registry and the lock; the generator
  that writes the C (`osprey-lean/tests/c_target.rs` compares it with Lean's meaning on chosen inputs).
-/

namespace runtime.ArcCountProofs
open runtime.ArcCount

inductive Op where
  | retain
  | drop

/-- What happens to a block: still owned, reclaimed with these calls left over, or immortal. -/
inductive End where
  | owned (rc : Int64)
  | reclaimed (left : List Op)
  | immortal

/-- The shipped decisions, one call after another, up to the reclaim. -/
def real (rc : Int64) : List Op → End
  | [] => if rc < 0 then .immortal else .owned rc
  | .retain :: rest => real (dup rc) rest
  | .drop :: rest => if frees rc then .reclaimed rest else real (drop rc) rest

/-- The claim, on unbounded owners. One owner more than the header can hold pins the block for good. -/
def wanted (n : Nat) : List Op → End
  | [] => .owned (Int64.ofNat n)
  | .retain :: rest => if n = 2147483647 then .immortal else wanted (n + 1) rest
  | .drop :: rest => if n = 1 then .reclaimed rest else wanted (n - 1) rest

theorem immortal_stays (ops : List Op) : real (-1) ops = .immortal := by
  induction ops with
  | nil => rfl
  | cons op rest ih =>
    cases op
    · show real (dup (-1)) rest = _
      rw [show dup (-1) = -1 by decide]; exact ih
    · show (if frees (-1) then _ else real (drop (-1)) rest) = _
      rw [show frees (-1) = false by decide, show drop (-1) = -1 by decide]; exact ih

private theorem word (n : Nat) (h : n ≤ 2147483647) : (Int64.ofNat n).toInt = (n : Int) := by
  rw [← Int64.ofInt_eq_ofNat, Int64.toInt_ofInt_of_le] <;> omega

/-- For every number of owners the header can hold and every sequence of retains and drops. -/
theorem every_sequence (ops : List Op) : ∀ n : Nat, 1 ≤ n → n ≤ 2147483647 →
    real (Int64.ofNat n) ops = wanted n ops := by
  induction ops with
  | nil =>
    intro n h1 h2
    have : ¬ Int64.ofNat n < 0 := by
      rw [Int64.lt_iff_toInt_lt, word n h2]; simp
    simp [real, wanted, this]
  | cons op rest ih =>
    intro n h1 h2
    have pos : ¬ Int64.ofNat n ≤ 0 := by
      rw [Int64.le_iff_toInt_le, word n h2]; simp; omega
    have top : (Int64.ofNat n = 2147483647) ↔ n = 2147483647 := by
      rw [← Int64.toInt_inj, word n h2]
      show (n : Int) = 2147483647 ↔ _; omega
    have one : (Int64.ofNat n = 1) ↔ n = 1 := by
      rw [← Int64.toInt_inj, word n h2]
      show (n : Int) = 1 ↔ _; omega
    cases op
    · show real (dup (Int64.ofNat n)) rest = _
      by_cases big : n = 2147483647
      · have : dup (Int64.ofNat n) = -1 := by simp [dup, top.mpr big]
        rw [this, immortal_stays]; simp [wanted, big]
      · have : dup (Int64.ofNat n) = Int64.ofNat (n + 1) := by
          simp [dup, pos, mt top.mp big, Int64.ofNat_add]
        rw [this, ih (n + 1) (by omega) (by omega)]; simp [wanted, big]
    · show (if frees (Int64.ofNat n) then _ else real (drop (Int64.ofNat n)) rest) = _
      by_cases last : n = 1
      · simp [frees, wanted, last]
      · have no : frees (Int64.ofNat n) = false := by simp [frees, mt one.mp last]
        have less : drop (Int64.ofNat n) = Int64.ofNat (n - 1) := by
          have split : n = (n - 1) + 1 := by omega
          have back : Int64.ofNat n = Int64.ofNat (n - 1) + 1 := by
            conv => lhs; rw [split, Int64.ofNat_add]
            rfl
          unfold drop; rw [if_neg pos, back, Int64.add_sub_cancel]
        rw [no, less, ih (n - 1) (by omega) (by omega)]; simp [wanted, last]


private theorem narrows (y : Int64) (low : -2147483648 ≤ y.toInt) (high : y.toInt < 2147483648) :
    y.toInt32.toInt64 = y := by
  rw [← Int64.toInt_inj, Int32.toInt_toInt64, Int64.toInt_toInt32, Int.bmod_eq_of_le] <;> omega

/-- What C stores fits the 32-bit header word, so narrowing it changes nothing.

    If this is false: a count is cut short when it is stored, so a block can be freed while part of the program still
    uses it, or never be freed. -/
theorem fits_header (rc : Int32) :
    (dup rc.toInt64).toInt32.toInt64 = dup rc.toInt64 ∧ (drop rc.toInt64).toInt32.toInt64 = drop rc.toInt64 := by
  have l := Int32.le_toInt rc
  have h := Int32.toInt_lt rc
  have w : rc.toInt64.toInt = rc.toInt := Int32.toInt_toInt64 rc
  constructor
  · unfold dup
    split
    · exact narrows _ (by omega) (by omega)
    split
    · decide
    rename_i pos top
    rw [Int64.le_iff_toInt_le] at pos
    have z : (0 : Int64).toInt = 0 := by decide
    have o : (1 : Int64).toInt = 1 := by decide
    have m : rc.toInt ≠ 2147483647 := by
      intro e; apply top; rw [beq_iff_eq, ← Int64.toInt_inj, w, e]; decide
    have sum : (rc.toInt64 + 1).toInt = rc.toInt + 1 := by
      rw [Int64.toInt_add, w, o, Int.bmod_eq_of_le] <;> omega
    exact narrows _ (by omega) (by omega)
  · unfold drop
    split
    · exact narrows _ (by omega) (by omega)
    rename_i pos
    rw [Int64.le_iff_toInt_le] at pos
    have z : (0 : Int64).toInt = 0 := by decide
    have o : (1 : Int64).toInt = 1 := by decide
    have less : (rc.toInt64 - 1).toInt = rc.toInt - 1 := by
      rw [Int64.toInt_sub, w, o, Int.bmod_eq_of_le] <;> omega
    exact narrows _ (by omega) (by omega)

/-- An uncounted block is left exactly as it was, so C need not write it. -/
theorem uncounted_untouched (rc : Int64) (h : counted rc = false) :
    dup rc = rc ∧ drop rc = rc ∧ frees rc = false := by
  have low : rc ≤ 0 := by
    simp [counted] at h; exact h
  refine ⟨by simp [dup, low], by simp [drop, low], ?_⟩
  simp only [frees, beq_eq_false_iff_ne]
  intro one; subst one; exact absurd low (by decide)

end runtime.ArcCountProofs
