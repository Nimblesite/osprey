/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-BOUNDS-PHI] [GC-ARC-PERCEUS] [FAILURE-EXPLICIT]
   Theorems about the LLVM IR the Osprey compiler emits under `--memory=arc` for
   `src/osprey/examples/proof/safety/bounds_and_phi.osp`:
   1. `safeGet(xs, i)`: FIVE CHOSEN CALLS ONLY. On the list `[10, 20, 30]`, indices `0` and
      `2` return `Result.Success` (tag `0`) with the element, and `-1` and `3` return
      `Result.Error` (tag `2`, `IndexOutOfBounds`); index `0` of the empty list does too.
      No other list or index is covered.
   2. `safeIf(xs, x, cond)`: conditional ARC branch/phi join — on `true`, appends
      in place, or copies and releases the old list exactly once; on `false`, transfers `xs` without
      releasing it (zero leaks, zero UAF on both paths, for all `x` and all `xs` that the caller alone owns, kept
      as a trie or flat).
   3. `main()`: end-to-end list builder + `safeIf` + `safeGet` returns `10` with
      zero live heap blocks after ARC teardown.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_alloc_tagged`, `osp_alloc_tagged_noinit`,
   `osp_mem_boot`, `osp_prof_boot`, `osp_release`, `osprey_list_append_take`, `osprey_list_builder_new_of`,
   `osprey_list_builder_push_borrowed`, `osprey_list_builder_seal`, `osprey_list_length`, `osprey_list_try_get`)
   does what `LlvmSubset` says it does (`LlvmSubset/Runtime.lean` and the files beside it).
   `_test_gate_runtime-table` tests that description against the C runtime on scripted calls, and is not known to
   cover every call listed here. No theorem ties the description to the runtime. THE DESCRIPTION IS KNOWN TO BE WRONG in places: it says an allocation always succeeds, and the real `osp_alloc` returns NULL when memory runs out or the size is over 4294967295, after which this IR writes through address 0. So nothing here holds for a run in which an allocation fails.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedBoundsPhiMod

namespace EmittedBoundsAndPhi
open LlvmSubset

/-- Initial heap holding one scalar list `xs` at allocation 0. `room` is how the runtime stores it: `0` for a
    trie, or else flat, in one run of slots with room for that many elements. -/
def oneList (xs : List Val) (room : Nat) : St :=
  St.empty.allocated true 0 room [] (.list xs false false)

/-- Observable `Result<int, IndexOutOfBounds>`: `(tag, value, hasErrorObj)`. -/
structure GetSeen where
  tag : Option Val
  value : Option Val
  hasErr : Bool
  deriving DecidableEq, Repr

def observeGet (xs : List Val) (i : Int) : Option GetSeen :=
  match runFn EmittedBoundsPhiMod.module 8 EmittedBoundsPhiMod.«safeGet(ptr,i64)»
      [.ptr 0 0, .int i] (oneList xs 0) with
  | .ok (.ptr b 0, after) => do
    let blk ← after.mem[b]?
    let hasErr := match blk.cells.lookup 16 with
      | some (.ptr _ _) => true
      | _ => false
    return ⟨blk.cells.lookup 8, blk.cells.lookup 0, hasErr⟩
  | _ => none

/-! ### 1. `safeGet` (bounds-checked `listGet`) -/

def sampleList : List Val := [.int 10, .int 20, .int 30]

-- WEAK: it only repeats the code.
theorem safeGet_in_bounds_first :
    observeGet sampleList 0 = some ⟨some (.int 0), some (.int 10), false⟩ := by kernel_rfl

-- WEAK: it only repeats the code.
theorem safeGet_in_bounds_last :
    observeGet sampleList 2 = some ⟨some (.int 0), some (.int 30), false⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem safeGet_oob_negative :
    observeGet sampleList (-1) = some ⟨some (.int 2), some (.int 0), true⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem safeGet_oob_at_len :
    observeGet sampleList 3 = some ⟨some (.int 2), some (.int 0), true⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem safeGet_oob_empty :
    observeGet [] 0 = some ⟨some (.int 2), some (.int 0), true⟩ := by kernel_rfl

/-! ### 2. `safeIf` (conditional ARC phi join) -/

structure IfSeen where
  result : Option Obj
  live : List (Obj × Nat)
  freed : Nat
  deriving DecidableEq, Repr

def observeIf (xs : List Val) (room : Nat) (x : Int) (cond : Bool) : Except Fault IfSeen :=
  (runFn EmittedBoundsPhiMod.module 16 EmittedBoundsPhiMod.«safeIf(ptr,i64,i1)»
      [.ptr 0 0, .int x, .int (if cond then 1 else 0)] (oneList xs room)).map fun (v, s) =>
    let heap := s.mem.filter (·.heap)
    let res := match v with
      | .ptr b 0 => (s.mem[b]?).map (·.obj)
      | _ => none
    ⟨res, (heap.filter (·.live)).map fun b => (b.obj, b.rc), (heap.filter (!·.live)).length⟩

/-- Whether the runtime writes one more element into the list `xs` itself, given that the caller alone owns it
    ([BUILTIN-LIST-APPEND]). A trie must hold an element already and have room; a flat list must have a free slot.
    If not, the list is copied into a longer one and freed. -/
def fits (xs : List Val) (room : Nat) : Bool :=
  if Nat.beq room 0 then !xs.isEmpty && trieHasRoom xs.length else Nat.blt xs.length room

/-- For EVERY list `xs` that the caller alone owns, kept as a trie or flat with any `room`, EVERY scalar `x`, and
    BOTH branches of `cond`, the compiler's `--memory=arc` IR returns
    the right list with `rc = 1` and nothing else alive. On `true` the old list became it, or was freed exactly
    once; on `false` nothing is freed.
    If false: one branch leaks the list, frees it twice, or frees the one it returns. -/
theorem safeIf_both_branches (xs : List Val) (room : Nat) (x : Int) (cond : Bool) :
    observeIf xs room x cond =
      .ok (if cond then
          ⟨some (.list (xs ++ [.int x]) false false),
           [(.list (xs ++ [.int x]) false false, 1)], if fits xs room then 0 else 1⟩
        else
          ⟨some (.list xs false false),
           [(.list xs false false, 1)], 0⟩) := by
  cases cond with
  | false => kernel_rfl
  | true =>
    cases room with
    | succ slots => kernel_split (fits xs slots.succ)
    | zero =>
      cases xs with
      | nil => kernel_rfl
      | cons first rest => kernel_split (fits (first :: rest) 0)

/-! ### 3. `main()` (end-to-end list builder + `safeIf` + `safeGet` + ARC teardown) -/

def observeMain : Except Fault (Val × Nat) :=
  (runFn EmittedBoundsPhiMod.module 64 EmittedBoundsPhiMod.«main()» [] St.empty).map fun (v, s) =>
    (v, ((s.mem.filter (·.heap)).filter (·.live)).length)

set_option maxRecDepth 64000 in
set_option maxHeartbeats 8000000 in
/-- `main()` builds `[10, 20, 30]`, appends `40` via `safeIf`, reads index `0` (`10`)
    via `safeGet`, and releases every temporary list, header, and Result block, leaving
    `0` live heap blocks. -/
theorem main_runs_clean :
    observeMain = .ok (.int 10, 0) := by
  kernel_rfl

end EmittedBoundsAndPhi
