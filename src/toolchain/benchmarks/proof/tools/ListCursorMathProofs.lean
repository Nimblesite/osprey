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

/-- For a run of a list, the load happens for exactly the indexes the run holds. A negative index, and every index
    outside the run, misses.
    Given low: src/toolchain/compiler/runtime/list_rebuild.c#osprey_list_read_chunk (byte/flat runs start at 0; tree runs start at chunkFrom - offset ≥ 0 after chunkReadable)
    Given size: src/toolchain/compiler/runtime/list_rebuild.c#osprey_list_read_chunk (byte/flat runs hold length > 0 after chunkReadable; tree runs hold chunkTo - chunkFrom ≥ 0; empty cursors start at 0)
    Given high: src/toolchain/compiler/runtime/list_rebuild.c#osprey_list_read_chunk (chunkReadable bounds length ≤ chunkLimit and offset ≤ chunkLimit, keeping first + count < 2^63)
    If false: a compiled program reads a list element at a negative or too large index and gets another object's
    bytes, or crashes, instead of being told the element is missing. -/
theorem hit_iff_held (index first count : BitVec 64) (low : 0 ≤ first.toInt) (size : 0 ≤ count.toInt)
    (high : first.toInt + count.toInt < 2 ^ 63) :
    outside index first count = false ↔ first.toInt ≤ index.toInt ∧ index.toInt < first.toInt + count.toInt := by
  have i := index.isLt
  have f := first.isLt
  have c := count.isLt
  have same : outside index first count = false ↔ (index - first).toNat < count.toNat := by
    unfold outside
    rw [← BitVec.lt_def]
    split <;> simp [*]
  rw [same, BitVec.toNat_sub]
  rw [BitVec.toInt_eq_toNat_cond] at low size ⊢
  rw [BitVec.toInt_eq_toNat_cond, BitVec.toInt_eq_toNat_cond]
  rw [BitVec.toInt_eq_toNat_cond, BitVec.toInt_eq_toNat_cond] at high
  split at low <;> split at size <;> split <;> split at high <;> first | omega | (split at high <;> omega)

end codegen.ListCursorMathProofs
