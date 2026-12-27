/- [IR-LEAN-LIST-RULES] [MEM-OWNERSHIP-STATIC-SHARING] (#617)
   Proves the compiled C of the List<T> in-place persistence ownership decisions
   in `src/toolchain/compiler/runtime/list_runtime.c` (`list_rules.h`,
   generated into `list_rules_gen.h` from `list_rules.lean`):
   - `osp_list_own_after_share`: revoking ownership clears ANY ownership level
     to SHARED (0) across all arbitrary 64-bit integers.
   - `osp_list_own_after_append`: empty or full-tail append grants SPINE (3);
     partial-tail append shares `root` and grants only TAIL (2), never SPINE.
   - `osp_list_own_after_prepend`: empty prepend grants SPINE (3); prepend into
     tail grants TAIL (2); prepend into front grants FRONT (1), never TAIL/SPINE.
   - `osp_list_can_append_chunk`: for ALL flags and ALL arbitrary 64-bit `own`
     and `tailCount`, RC-free spine chunk insertion requires `own == 3` (SPINE)
     and `tailCount == 32`.
   - `osp_list_can_fill_front`: for ALL flags and ALL arbitrary 64-bit `own`,
     in-place front mutation requires `own > 1` when writing `tail` and strictly
     `own == 1` (FRONT) when writing `front` (never TAIL or SPINE, which share `front`).
   - `osp_list_concat_uses_append` (#565): for ALL arbitrary 64-bit `aLen`, `bLen`,
     `aOffset` and `aNotBytes`, `osprey_list_concat` never enters `append_block` on
     byte-packed lists, short left lists (`≤ 32`), trimmed sliding windows needing
     compaction (`aOffset > aLen`), or large right lists (`bLen > 32` and `> aLen / 32`).

   `EmittedListRt` is generated on every run by `scripts/proof/list-rules-ir-lean.sh`
   from clang-compiled LLVM IR of `list_runtime.c` via `ir_lean`.

   WHAT THIS IS ABOUT: the rules as the gate's clang compiles them with the command that builds
   `bin/list_runtime.o`, nothing added. NOT COVERED: the callers of the rules and the other objects' copies.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedListRt

namespace EmittedListRules
open LlvmSubset

/-- Run compiled function `index` of `EmittedListRt` on `args`; its return value. -/
def run := runLeaf EmittedListRt.module

/-! ### `osp_list_own_after_share` -/

/-- Revoking ownership on any share/alias clears EVERY ownership level to SHARED (0). -/
theorem own_after_share_exact (own : Int) :
    run EmittedListRt.«osp_list_own_after_share» [.int own] = .ok (.int 0) := by
  kernel_rfl

/-! ### `osp_list_own_after_append` -/

/-- Exact ownership level granted by `osprey_list_append_of` for every flag pair. -/
theorem own_after_append_exact (wasEmpty tailFull : Bool) :
    run EmittedListRt.«osp_list_own_after_append» [flag wasEmpty, flag tailFull]
      = .ok (.int (if wasEmpty || tailFull then 3 else 2)) := by
  cases wasEmpty <;> cases tailFull <;> kernel_rfl

/-! ### `osp_list_own_after_prepend` -/

/-- Exact ownership level granted by `osprey_list_prepend_of` for every flag pair. -/
theorem own_after_prepend_exact (wasEmpty intoTail : Bool) :
    run EmittedListRt.«osp_list_own_after_prepend» [flag wasEmpty, flag intoTail]
      = .ok (.int (if wasEmpty then 3 else if intoTail then 2 else 1)) := by
  cases wasEmpty <;> cases intoTail <;> kernel_rfl

/-! ### `osp_list_can_fill_tail` -/

/-- Exact characterization of `osp_list_can_fill_tail` over ALL 3 flags and ALL 64-bit `own`/`tailCount`. -/
theorem can_fill_tail_exact
    (sameMade sameKind notBytes : Bool) (own tailCount : Int) :
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int own, .int tailCount]
      = .ok (flag (sameMade && sameKind && notBytes &&
                   intLt (asSigned 64 1) (asSigned 64 own) &&
                   intLt (asSigned 64 tailCount) (asSigned 64 32))) := by
  run_leaf []

/-- SHARED (0) and FRONT-only (1) headers can NEVER mutate `l->tail` in place, for any `tailCount`. -/
theorem shared_or_front_never_fills_tail
    (sameMade sameKind notBytes : Bool) (tailCount : Int) :
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int 0, .int tailCount] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int 1, .int tailCount] = .ok (.int 0) := by
  constructor <;> rw [can_fill_tail_exact] <;>
    cases sameMade <;> cases sameKind <;> cases notBytes <;> rfl

/-- Kernel-reduction witness: FRONT-only (1) at partial tail (1) cannot fill tail. -/
theorem front_only_partial_never_fills_tail (sameMade sameKind notBytes : Bool) :
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int 1, .int 1] = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> kernel_rfl

/-- Kernel-reduction witness: SPINE (3) at full tail (32) cannot fill tail (no 33rd-slot OOB write). -/
theorem full_tail_never_fills_tail (sameMade sameKind notBytes : Bool) :
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int 3, .int 32] = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> kernel_rfl

/-! ### `osp_list_can_append_chunk` -/

/-- Exact characterization of `osp_list_can_append_chunk` over ALL flags and ALL 64-bit ints. -/
theorem can_append_chunk_exact (sameMade sameKind notBytes : Bool) (own tailCount : Int) :
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int own, .int tailCount]
      = .ok (flag (sameMade && sameKind && notBytes &&
                   intEq (asSigned 64 own) 3 &&
                   intEq (asSigned 64 tailCount) 32)) := by
  run_leaf []

/-- Neither SHARED (0), FRONT (1), nor TAIL-only (2) may ever mutate the trie spine without RC. -/
theorem non_spine_never_appends_chunk (sameMade sameKind notBytes : Bool) (tailCount : Int) :
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 0, .int tailCount] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 1, .int tailCount] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 2, .int tailCount] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_⟩ <;> rw [can_append_chunk_exact] <;>
    cases sameMade <;> cases sameKind <;> cases notBytes <;> rfl

/-- Kernel-reduction witness: TAIL-only (2) at full tail (32) still cannot append chunk. -/
theorem tail_only_full_never_appends_chunk (sameMade sameKind notBytes : Bool) :
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 2, .int 32] = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> kernel_rfl

/-- Kernel-reduction witness: SPINE (3) at partial tail (31) cannot append chunk. -/
theorem spine_partial_never_appends_chunk (sameMade sameKind notBytes : Bool) :
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 3, .int 31] = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> kernel_rfl

/-! ### `osp_list_can_fill_front` -/

/-- Exact characterization of `osp_list_can_fill_front` over ALL 5 flags and ALL 64-bit `own`. -/
theorem can_fill_front_exact
    (sameMade sameKind notBytes hasFrontRoom frontIsTail : Bool) (own : Int) :
    run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, .int own, flag hasFrontRoom, flag frontIsTail]
      = .ok (flag (sameMade && sameKind && notBytes && hasFrontRoom &&
                   (if frontIsTail then intLt 1 (asSigned 64 own)
                    else intEq (asSigned 64 own) 1))) := by
  run_leaf []

/-- A SHARED (0) header can NEVER fill front in place, whether targeting front or tail. -/
theorem shared_never_fills_front (sameMade sameKind notBytes hasFrontRoom frontIsTail : Bool) :
    run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, .int 0, flag hasFrontRoom, flag frontIsTail]
      = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;>
    cases hasFrontRoom <;> cases frontIsTail <;> kernel_rfl

/-- TAIL (2) and SPINE (3) headers share `front` and can NEVER mutate `l->front` in place. -/
theorem tail_or_spine_never_fills_shared_front (sameMade sameKind notBytes hasFrontRoom : Bool) :
    run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, .int 2, flag hasFrontRoom, flag false]
      = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, .int 3, flag hasFrontRoom, flag false]
      = .ok (.int 0) := by
  constructor <;>
    cases sameMade <;> cases sameKind <;> cases notBytes <;> cases hasFrontRoom <;> kernel_rfl

/-! ### End-to-end composed transitions -/

/-- Composing share revocation into tail, chunk, and front gates forbids every in-place mutation. -/
theorem share_revokes_all_writes
    (own tailCount : Int) (sameMade sameKind notBytes hasFrontRoom frontIsTail : Bool) :
    (do
      let shared ← run EmittedListRt.«osp_list_own_after_share» [.int own]
      let t ← run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, shared, .int tailCount]
      let c ← run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, shared, .int tailCount]
      let f ← run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, shared, flag hasFrontRoom, flag frontIsTail]
      pure (t, c, f))
      = .ok (.int 0, .int 0, .int 0) := by
  rw [own_after_share_exact]
  dsimp only [Bind.bind, Except.bind]
  rw [(shared_or_front_never_fills_tail sameMade sameKind notBytes tailCount).1]
  dsimp only [Bind.bind, Except.bind]
  rw [(non_spine_never_appends_chunk sameMade sameKind notBytes tailCount).1]
  dsimp only [Bind.bind, Except.bind]
  rw [shared_never_fills_front]
  kernel_rfl

/-- Partial-tail `append_of` shares `root`, so its output can NEVER authorize `append_chunk`. -/
theorem append_partial_never_grants_spine
    (sameMade sameKind notBytes : Bool) (tailCount : Int) :
    (do
      let own ← run EmittedListRt.«osp_list_own_after_append» [flag false, flag false]
      run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, own, .int tailCount])
      = .ok (.int 0) := by
  have hown : run EmittedListRt.«osp_list_own_after_append» [flag false, flag false] = .ok (.int 2) := by
    kernel_rfl
  rw [hown]
  dsimp only [Bind.bind, Except.bind]
  exact (non_spine_never_appends_chunk sameMade sameKind notBytes tailCount).2.2

/-- Front-chunk `prepend_of` shares `tail`, so its output can NEVER authorize tail-side writes. -/
theorem prepend_front_never_grants_tail_front
    (sameMade sameKind notBytes hasFrontRoom : Bool) :
    (do
      let own ← run EmittedListRt.«osp_list_own_after_prepend» [flag false, flag false]
      run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, own, flag hasFrontRoom, flag true])
      = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> cases hasFrontRoom <;> kernel_rfl

/-! ### `osp_list_concat_uses_append` (#565) -/

private theorem bool_reorder (p1 p2 p3 p4 aNotBytes : Bool) :
    (aNotBytes && (p4 && (p3 && (p1 || p2)))) = ((p1 || p2) && p3 && p4 && aNotBytes) := by
  cases p1 <;> cases p2 <;> cases p3 <;> cases p4 <;> cases aNotBytes <;> rfl

/-- The compiled quotient: the left length over the leaf width, divided as signed words. -/
private theorem leaf_quotient (aLen : Int) :
    binary .sdiv 64 (.int aLen) (.int 32) = .ok (.int (wrap 64 ((asSigned 64 aLen).tdiv 32))) := by
  have width : asSigned 64 32 = 32 := by kernel_rfl
  have divides : signedDivide 64 aLen 32 = .ok ((asSigned 64 aLen).tdiv 32) := by
    simp only [signedDivide, forceInt_eq, width, show intEq 32 0 = false from rfl, show intEq 32 (-1) = false from rfl,
      Bool.and_false, Bool.or_self, Bool.false_eq_true, ↓reduceIte]
    rw [if_neg (by decide), truncatedQuotient_eq_tdiv 64 _ _ (by decide)]
  simp only [binary, divides]
  kernel_rfl

/-- A left list longer than one leaf has the same quotient read unsigned, as the claim reads it. -/
private theorem long_quotient (aLen : Int) (long : intLt 32 (asSigned 64 aLen) = true) :
    asSigned 64 (wrap 64 ((asSigned 64 aLen).tdiv 32)) = asSigned 64 (unsigned 64 aLen / 32) := by
  have whole : (0 : Int) < ((2 ^ 64 : Nat) : Int) := by decide
  obtain ⟨u, read⟩ : ∃ u : Nat, unsigned 64 aLen = Int.ofNat u :=
    ⟨_, (Int.toNat_of_nonneg (Int.emod_nonneg aLen (Int.ne_of_gt whole))).symm⟩
  have under : Int.ofNat u < ((2 ^ 64 : Nat) : Int) := read ▸ Int.emod_lt_of_pos aLen whole
  have plain : ∀ v : Int, asSigned 64 v = wrap 64 v := fun v => if_neg (by decide)
  have signed : asSigned 64 aLen =
      if Int.ofNat u < ((2 ^ 63 : Nat) : Int) then Int.ofNat u else Int.ofNat u - ((2 ^ 64 : Nat) : Int) :=
    read ▸ (plain aLen).trans (wrap_opened 64 (by decide) aLen)
  have above := (intLt_iff _ _).mp long
  have positive : asSigned 64 aLen = Int.ofNat u := by
    rw [signed] at above ⊢
    by_cases small : Int.ofNat u < ((2 ^ 63 : Nat) : Int)
    · rw [if_pos small]
    · rw [if_neg small] at above
      exact absurd above (Int.not_lt.mpr (Int.le_of_lt (Int.lt_trans (Int.sub_neg_of_lt under) (by decide))))
  have small : u / 32 < 2 ^ 63 :=
    (Nat.div_lt_iff_lt_mul (by decide)).mpr (Nat.lt_trans (Int.ofNat_lt.mp under) (by decide))
  have kept : wrap 64 (Int.ofNat (u / 32)) = Int.ofNat (u / 32) :=
    wrap_64_kept _ (Int.le_trans (by decide) (Int.natCast_nonneg _)) (Int.ofNat_lt.mpr small)
  rw [positive, read, show (Int.ofNat u).tdiv 32 = Int.ofNat (u / 32) from rfl,
    show Int.ofNat u / 32 = Int.ofNat (u / 32) from rfl, kept]

/-- Exact characterization of `osp_list_concat_uses_append` over ALL 64-bit
    `aLen`, `bLen`, `aOffset` and `aNotBytes` (#565). -/
theorem concat_uses_append_exact (aLen bLen aOffset : Int) (aNotBytes : Bool) :
    run EmittedListRt.«osp_list_concat_uses_append»
        [.int aLen, .int bLen, .int aOffset, flag aNotBytes]
      = .ok (flag ((intLt (asSigned 64 bLen) 33 ||
                    intLe (asSigned 64 bLen) (asSigned 64 (unsigned 64 aLen / 32))) &&
                   intLt 32 (asSigned 64 aLen) &&
                   intLe (asSigned 64 aOffset) (asSigned 64 aLen) &&
                   aNotBytes)) := by
  rw [← bool_reorder]
  have code : run EmittedListRt.«osp_list_concat_uses_append»
        [.int aLen, .int bLen, .int aOffset, flag aNotBytes]
      = .ok (flag (aNotBytes && (intLe (asSigned 64 aOffset) (asSigned 64 aLen) &&
          (intLt 32 (asSigned 64 aLen) &&
            (intLt (asSigned 64 bLen) 33 ||
             intLe (asSigned 64 bLen) (asSigned 64 (wrap 64 ((asSigned 64 aLen).tdiv 32)))))))) := by
    run_leaf [leaf_quotient aLen]
  rw [code]
  cases long : intLt 32 (asSigned 64 aLen)
  · simp only [Bool.false_and, Bool.and_false]
  rw [long_quotient aLen long]

/-- Byte-packed left lists (`aNotBytes = false`) NEVER enter `append_block`. -/
theorem concat_bytes_never_appends (aLen bLen aOffset : Int) :
    run EmittedListRt.«osp_list_concat_uses_append»
        [.int aLen, .int bLen, .int aOffset, flag false] = .ok (.int 0) := by
  rw [concat_uses_append_exact aLen bLen aOffset false, Bool.and_false]
  rfl

/-- Trimmed sliding windows (`aOffset > aLen`) ALWAYS compact via builder, never append. -/
theorem concat_trimmed_history_compacts (aLen bLen aOffset : Int) (aNotBytes : Bool)
    (htrimmed : intLe (asSigned 64 aOffset) (asSigned 64 aLen) = false) :
    run EmittedListRt.«osp_list_concat_uses_append»
        [.int aLen, .int bLen, .int aOffset, flag aNotBytes] = .ok (.int 0) := by
  rw [concat_uses_append_exact aLen bLen aOffset aNotBytes, htrimmed,
    Bool.and_false, Bool.false_and]
  rfl

/-- Left lists of length `≤ 32` NEVER take the append fast path. -/
theorem concat_short_left_never_appends (aLen bLen aOffset : Int) (aNotBytes : Bool)
    (hshort : intLt 32 (asSigned 64 aLen) = false) :
    run EmittedListRt.«osp_list_concat_uses_append»
        [.int aLen, .int bLen, .int aOffset, flag aNotBytes] = .ok (.int 0) := by
  rw [concat_uses_append_exact aLen bLen aOffset aNotBytes, hshort,
    Bool.and_false, Bool.false_and, Bool.false_and]
  rfl

/-- Large right lists (`bLen > 32` and `bLen > aLen / 32`) ALWAYS rebuild instead of appending. -/
theorem concat_large_right_rebuilds (aLen bLen aOffset : Int) (aNotBytes : Bool)
    (hgt32 : intLt (asSigned 64 bLen) 33 = false)
    (hgtFrac : intLe (asSigned 64 bLen) (asSigned 64 (unsigned 64 aLen / 32)) = false) :
    run EmittedListRt.«osp_list_concat_uses_append»
        [.int aLen, .int bLen, .int aOffset, flag aNotBytes] = .ok (.int 0) := by
  rw [concat_uses_append_exact, hgt32, hgtFrac]
  rfl

/-- Kernel-reduction witness: byte-packed left list (64) never appends. -/
theorem concat_bytes_witness :
    run EmittedListRt.«osp_list_concat_uses_append» [.int 64, .int 1, .int 0, flag false] =
      .ok (.int 0) := by kernel_rfl

/-- Kernel-reduction witness: trimmed window (`aOffset = 65 > aLen = 64`) always compacts. -/
theorem concat_trimmed_witness :
    run EmittedListRt.«osp_list_concat_uses_append» [.int 64, .int 1, .int 65, flag true] =
      .ok (.int 0) := by kernel_rfl

/-- Kernel-reduction witness: left list at boundary `aLen = 32` never appends. -/
theorem concat_short_left_witness :
    run EmittedListRt.«osp_list_concat_uses_append» [.int 32, .int 1, .int 0, flag true] =
      .ok (.int 0) := by kernel_rfl

/-- Kernel-reduction witness: right list `bLen = 33 > 64 / 32` always rebuilds. -/
theorem concat_large_right_witness :
    run EmittedListRt.«osp_list_concat_uses_append» [.int 64, .int 33, .int 0, flag true] =
      .ok (.int 0) := by kernel_rfl

end EmittedListRules
