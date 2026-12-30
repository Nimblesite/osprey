/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents who did not write it have signed it
   ([PROOF-GUARD-SIGNED]). A commit on this file names no session, so nobody knows who wrote it. -/
import cursor_math

/-!
  The load through a list cursor stays inside the run the cursor holds ([BUILTIN-LIST-GET], [CORRECT-BY-CONSTRUCTION]).
  `list_cursor.rs` calls `outside`, written in LLVM IR from `cursor_math.lean`, and loads element `index - first` of
  the run only where the answer is false.

  Not proved here: that the run the runtime gave really holds `count` elements, and that `list_cursor.rs` loads only
  on the answer false. Trusted: Lean, and the generator's LLVM target.
-/

namespace codegen.ListCursorMathProofs

open codegen.CursorMath

/-- The load happens for exactly the `count` indexes that begin with `first`, and for no other word: `first`, the next one, and so on.
    This holds for any three words. A run that reaches the end of a word goes on at 0; the runtime hands out no such run, for
    `chunkReadable` in `list_rebuild.c` keeps every length and offset below `chunkLimit`. A negative index is a word far above every run.
    If false: a compiled program reads a list element at a negative or too large index and gets another object's
    bytes, or crashes, instead of being told the element is missing. -/
theorem hit_iff_held (index first count : BitVec 64) :
    outside index first count = false ↔ ∃ step : Nat, step < count.toNat ∧ index.toNat = (first.toNat + step) % 2 ^ 64 := by
  have i := index.isLt
  have f := first.isLt
  have same : outside index first count = false ↔ (index - first).toNat < count.toNat := by
    unfold outside
    rw [← BitVec.lt_def]
    split <;> simp [*]
  rw [same, BitVec.toNat_sub]
  constructor
  · intro held
    exact ⟨_, held, by omega⟩
  · rintro ⟨step, few, at_step⟩
    have := count.isLt
    omega

end codegen.ListCursorMathProofs
