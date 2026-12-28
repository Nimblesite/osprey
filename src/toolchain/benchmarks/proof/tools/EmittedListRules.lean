/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-LIST-RULES] [MEM-OWNERSHIP-STATIC-SHARING] (#617)
   What the compiled C of the List<T> ownership decisions in
   `src/toolchain/compiler/runtime/list_runtime.c` (`list_rules.h`, generated into
   `list_rules_gen.h` from `list_rules.lean`) answer, for every 64-bit word and every flag: exactly when the list that an append or a prepend made may write its tail, its
   front or its spine in place, and that it may write none of them once it is shared.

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

-- WEAK: it only repeats the code.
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

/-! ### `osp_list_can_append_chunk` -/

/-- Exact characterization of `osp_list_can_append_chunk` over ALL flags and ALL 64-bit ints. -/
private theorem can_append_chunk_exact (sameMade sameKind notBytes : Bool) (own tailCount : Int) :
    run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, .int own, .int tailCount]
      = .ok (flag (sameMade && sameKind && notBytes &&
                   intEq (asSigned 64 own) 3 &&
                   intEq (asSigned 64 tailCount) 32)) := by
  run_leaf []

/-! ### What a list that was just made may do -/

private theorem own_after_append_exact (wasEmpty tailFull : Bool) :
    run EmittedListRt.«osp_list_own_after_append» [flag wasEmpty, flag tailFull] =
      .ok (.int (if wasEmpty || tailFull then 3 else 2)) := by
  cases wasEmpty <;> cases tailFull <;> kernel_rfl

private theorem own_after_prepend_exact (wasEmpty intoTail : Bool) :
    run EmittedListRt.«osp_list_own_after_prepend» [flag wasEmpty, flag intoTail] =
      .ok (.int (if wasEmpty then 3 else if intoTail then 2 else 1)) := by
  cases wasEmpty <;> cases intoTail <;> kernel_rfl

/-- What the list that an append made may do in place, for every tail count. Its next append fills a slot of the tail while
    there is one, and hangs a full tail in the tree only when the append made the whole spine: it started the list, or it
    hung a tail itself. Neither happens for a list of another maker or another kind, or for bytes, and neither once the
    list is shared: it then has the number 0, no right at all.
    If false: an append writes past the tail, or into a tail or a root that an older list still reads, and that list
    changes; or a loop that appends to its own list copies a leaf for every element. -/
theorem append_rights (sameMade sameKind notBytes wasEmpty tailFull : Bool) (tailCount : Int) :
    (do
      let own ← run EmittedListRt.«osp_list_own_after_append» [flag wasEmpty, flag tailFull]
      let fill ← run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, own, .int tailCount]
      let hang ← run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, own, .int tailCount]
      let shared ← run EmittedListRt.«osp_list_own_after_share» [own]
      let sharedFill ← run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, shared, .int tailCount]
      let sharedHang ← run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, shared, .int tailCount]
      pure (fill, hang, shared, sharedFill, sharedHang))
      = .ok (flag (sameMade && sameKind && notBytes && intLt (asSigned 64 tailCount) 32),
          flag (sameMade && sameKind && notBytes && (wasEmpty || tailFull) && intEq (asSigned 64 tailCount) 32),
          .int 0, .int 0, .int 0) := by
  rw [own_after_append_exact]
  dsimp only [Bind.bind, Except.bind]
  rw [can_fill_tail_exact, can_append_chunk_exact, own_after_share_exact]
  dsimp only
  rw [can_fill_tail_exact, can_append_chunk_exact, show asSigned 64 32 = 32 from by kernel_rfl]
  cases sameMade <;> cases sameKind <;> cases notBytes <;> cases wasEmpty <;> cases tailFull <;> rfl

private theorem fill_front_exact (sameMade sameKind notBytes hasRoom wasEmpty intoTail : Bool) :
    (do
      let own ← run EmittedListRt.«osp_list_own_after_prepend» [flag wasEmpty, flag intoTail]
      let made ← run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, own, flag hasRoom, flag (wasEmpty || intoTail)]
      let other ← run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, own, flag hasRoom, flag !(wasEmpty || intoTail)]
      let shared ← run EmittedListRt.«osp_list_own_after_share» [own]
      let front ← run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, shared, flag hasRoom, flag false]
      let tail ← run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, shared, flag hasRoom, flag true]
      pure (made, other, shared, front, tail))
      = .ok (flag (sameMade && sameKind && notBytes && hasRoom), .int 0, .int 0, .int 0, .int 0) := by
  cases sameMade <;> cases sameKind <;> cases notBytes <;> cases hasRoom <;> cases wasEmpty <;> cases intoTail <;>
    kernel_rfl

/-- What the list that a prepend made may do in place. It fills the leaf that the prepend made, front or tail, while that
    has room, and never the other leaf. A prepend that started the list made its one leaf, the tail. Only that one may hang
    a full tail in the tree, because any other shares the old list's root. Once the list is shared it has the number 0,
    no right at all, and its front and its tail are filled no more.
    If false: a later prepend or append writes into a leaf or a root that an older list still reads, and that list changes;
    or building a list from its front copies a leaf for every element. -/
theorem prepend_rights (sameMade sameKind notBytes hasRoom wasEmpty intoTail : Bool) (tailCount : Int) :
    (do
      let own ← run EmittedListRt.«osp_list_own_after_prepend» [flag wasEmpty, flag intoTail]
      let made ← run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, own, flag hasRoom, flag (wasEmpty || intoTail)]
      let other ← run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, own, flag hasRoom, flag !(wasEmpty || intoTail)]
      let shared ← run EmittedListRt.«osp_list_own_after_share» [own]
      let front ← run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, shared, flag hasRoom, flag false]
      let tail ← run EmittedListRt.«osp_list_can_fill_front»
        [flag sameMade, flag sameKind, flag notBytes, shared, flag hasRoom, flag true]
      pure (made, other, shared, front, tail))
      = .ok (flag (sameMade && sameKind && notBytes && hasRoom), .int 0, .int 0, .int 0, .int 0) ∧
    (do
      let own ← run EmittedListRt.«osp_list_own_after_prepend» [flag wasEmpty, flag intoTail]
      let fill ← run EmittedListRt.«osp_list_can_fill_tail»
        [flag sameMade, flag sameKind, flag notBytes, own, .int tailCount]
      let hang ← run EmittedListRt.«osp_list_can_append_chunk»
        [flag sameMade, flag sameKind, flag notBytes, own, .int tailCount]
      pure (fill, hang))
      = .ok (flag (sameMade && sameKind && notBytes && (wasEmpty || intoTail) && intLt (asSigned 64 tailCount) 32),
          flag (sameMade && sameKind && notBytes && wasEmpty && intEq (asSigned 64 tailCount) 32)) := by
  refine ⟨fill_front_exact .., ?_⟩
  rw [own_after_prepend_exact]
  dsimp only [Bind.bind, Except.bind]
  rw [can_fill_tail_exact, can_append_chunk_exact, show asSigned 64 32 = 32 from by kernel_rfl]
  cases sameMade <;> cases sameKind <;> cases notBytes <;> cases wasEmpty <;> cases intoTail <;> rfl

end EmittedListRules
