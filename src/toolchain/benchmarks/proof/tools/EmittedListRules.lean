/- [IR-LEAN-LIST-RULES] [MEM-OWNERSHIP-STATIC-SHARING] (#617)
   What the compiled C of the List<T> ownership decisions in
   `src/toolchain/compiler/runtime/list_runtime.c` (`list_rules.h`, generated into
   `list_rules_gen.h` from `list_rules.lean`) can never answer, for every 64-bit word and every flag:
   - after a share no owner is left that may write a tail, a spine or a front;
   - an append that shares its root hands out no right to write the spine;
   - a prepend that shares its tail hands out no right to write that tail, from either end;
   - no prepend to a list with elements hands out a right to write the spine, which it always shares.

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
private theorem own_after_share_exact (own : Int) :
    run EmittedListRt.«osp_list_own_after_share» [.int own] = .ok (.int 0) := by
  kernel_rfl

/-! ### `osp_list_can_fill_tail` -/

/-- Exact characterization of `osp_list_can_fill_tail` over ALL 3 flags and ALL 64-bit `own`/`tailCount`. -/
private theorem can_fill_tail_exact
    (sameMade sameKind notBytes : Bool) (own tailCount : Int) :
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int own, .int tailCount]
      = .ok (flag (sameMade && sameKind && notBytes &&
                   intLt (asSigned 64 1) (asSigned 64 own) &&
                   intLt (asSigned 64 tailCount) (asSigned 64 32))) := by
  run_leaf []

/-- SHARED (0) and FRONT-only (1) headers can NEVER mutate `l->tail` in place, for any `tailCount`. -/
private theorem shared_or_front_never_fills_tail
    (sameMade sameKind notBytes : Bool) (tailCount : Int) :
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int 0, .int tailCount] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, .int 1, .int tailCount] = .ok (.int 0) := by
  constructor <;> rw [can_fill_tail_exact] <;>
    cases sameMade <;> cases sameKind <;> cases notBytes <;> rfl

/-! ### `osp_list_can_append_chunk` -/

/-- Exact characterization of `osp_list_can_append_chunk` over ALL flags and ALL 64-bit ints. -/
private theorem can_append_chunk_exact (sameMade sameKind notBytes : Bool) (own tailCount : Int) :
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int own, .int tailCount]
      = .ok (flag (sameMade && sameKind && notBytes &&
                   intEq (asSigned 64 own) 3 &&
                   intEq (asSigned 64 tailCount) 32)) := by
  run_leaf []

/-- Neither SHARED (0), FRONT (1), nor TAIL-only (2) may ever mutate the trie spine without RC. -/
private theorem non_spine_never_appends_chunk (sameMade sameKind notBytes : Bool) (tailCount : Int) :
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 0, .int tailCount] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 1, .int tailCount] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int 2, .int tailCount] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_⟩ <;> rw [can_append_chunk_exact] <;>
    cases sameMade <;> cases sameKind <;> cases notBytes <;> rfl

/-! ### `osp_list_can_fill_front` -/

/-- A SHARED (0) header can NEVER fill front in place, whether targeting front or tail. -/
private theorem shared_never_fills_front (sameMade sameKind notBytes hasFrontRoom frontIsTail : Bool) :
    run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, .int 0, flag hasFrontRoom, flag frontIsTail]
      = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;>
    cases hasFrontRoom <;> cases frontIsTail <;> kernel_rfl

/-! ### End-to-end composed transitions -/

/-- Once a list is shared, no in-place write of its tail, spine or front is allowed any more.
    If false: one holder of a list appends to it, and every other holder's list changes as well. -/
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

/-- Partial-tail `append_of` shares `root`, so its output can NEVER authorize `append_chunk`.
    If false: a later append writes a chunk into the root that the older list still reads, and that list changes. -/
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

/-- No prepend to a list with elements in it hands out the right to hang a chunk in the tree, wherever the element went,
    because `prepend_covered` gives the new list the old list's root.
    If false: a later append writes a chunk into the root that the older list still reads, and that list changes. -/
theorem prepend_never_grants_spine (intoTail sameMade sameKind notBytes : Bool) (tailCount : Int) :
    (do
      let own ← run EmittedListRt.«osp_list_own_after_prepend» [flag false, flag intoTail]
      run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, own, .int tailCount])
      = .ok (.int 0) := by
  have hown : run EmittedListRt.«osp_list_own_after_prepend» [flag false, flag intoTail] =
      .ok (.int (if intoTail then 2 else 1)) := by
    cases intoTail <;> kernel_rfl
  rw [hown]
  dsimp only [Bind.bind, Except.bind]
  cases intoTail
  · exact (non_spine_never_appends_chunk sameMade sameKind notBytes tailCount).2.1
  · exact (non_spine_never_appends_chunk sameMade sameKind notBytes tailCount).2.2

/-- Front-chunk `prepend_of` shares `tail`, so its output can NEVER authorize a prepend into that tail.
    If false: a later prepend writes into the tail that the older list still reads, and that list changes. -/
theorem prepend_front_never_grants_tail_front
    (sameMade sameKind notBytes hasFrontRoom : Bool) :
    (do
      let own ← run EmittedListRt.«osp_list_own_after_prepend» [flag false, flag false]
      run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, own, flag hasFrontRoom, flag true])
      = .ok (.int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> cases hasFrontRoom <;> kernel_rfl

/-- Nor can it authorize an append into that tail, however many slots the tail has.
    If false: a later append writes into the tail that the older list still reads, and that list changes. -/
theorem prepend_front_never_fills_tail (sameMade sameKind notBytes : Bool) (tailCount : Int) :
    (do
      let own ← run EmittedListRt.«osp_list_own_after_prepend» [flag false, flag false]
      run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, own, .int tailCount])
      = .ok (.int 0) := by
  have hown : run EmittedListRt.«osp_list_own_after_prepend» [flag false, flag false] = .ok (.int 1) := by
    kernel_rfl
  rw [hown]
  dsimp only [Bind.bind, Except.bind]
  exact (shared_or_front_never_fills_tail sameMade sameKind notBytes tailCount).2

end EmittedListRules
