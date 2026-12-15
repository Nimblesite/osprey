/- [IR-LEAN-BOUNDS-PHI] [GC-ARC-PERCEUS] [FAILURE-EXPLICIT]
   Theorems about the LLVM IR the Osprey compiler emits under `--memory=arc` for
   `src/osprey/examples/proof/safety/bounds_and_phi.osp`:
   1. `safeGet(xs, i)`: in-bounds reads return `Result.Success` (tag `0`) with the
      exact element; negative and `i ≥ len` indices return `Result.Error` (tag `2`,
      `IndexOutOfBounds`) without reading out of bounds.
   2. `safeIf(xs, x, cond)`: conditional ARC branch/phi join — on `true`, appends
      and releases the old list exactly once; on `false`, transfers `xs` without
      releasing it (zero leaks, zero UAF on both paths for ALL `xs` and `x`).
   3. `main()`: end-to-end list builder + `safeIf` + `safeGet` returns `10` with
      zero live heap blocks after ARC teardown.
   4. Universal ledger soundness for all three functions via `LlvmSubset.run_follows_ledger`. -/
import LlvmSubset
import EmittedBoundsPhiMod

namespace EmittedBoundsAndPhi
open LlvmSubset

/-- Initial heap holding one scalar list `xs` at allocation 0. -/
def oneList (xs : List Val) : St :=
  St.empty.allocated true 0 0 [] (.list xs false false)

theorem oneList_good (xs : List Val) : Good (oneList xs) :=
  allocBlk_preserves true 0 0 [] (.list xs false false) St.empty 0 _ rfl St.empty_good

/-- Observable `Result<int, IndexOutOfBounds>`: `(tag, value, hasErrorObj)`. -/
structure GetSeen where
  tag : Option Val
  value : Option Val
  hasErr : Bool
  deriving DecidableEq, Repr

def observeGet (xs : List Val) (i : Int) : Option GetSeen :=
  match runFn EmittedBoundsPhiMod.module 8 EmittedBoundsPhiMod.«safeGet(ptr,i64)»
      [.ptr 0 0, .int i] (oneList xs) with
  | .ok (.ptr b 0, after) => do
    let blk ← after.mem[b]?
    let hasErr := match blk.cells.lookup 16 with
      | some (.ptr _ _) => true
      | _ => false
    return ⟨blk.cells.lookup 8, blk.cells.lookup 0, hasErr⟩
  | _ => none

/-! ### 1. `safeGet` (bounds-checked `listGet`) -/

def sampleList : List Val := [.int 10, .int 20, .int 30]

theorem safeGet_in_bounds_first :
    observeGet sampleList 0 = some ⟨some (.int 0), some (.int 10), false⟩ := by kernel_rfl

theorem safeGet_in_bounds_last :
    observeGet sampleList 2 = some ⟨some (.int 0), some (.int 30), false⟩ := by kernel_rfl

theorem safeGet_oob_negative :
    observeGet sampleList (-1) = some ⟨some (.int 2), some (.int 0), true⟩ := by kernel_rfl

theorem safeGet_oob_at_len :
    observeGet sampleList 3 = some ⟨some (.int 2), some (.int 0), true⟩ := by kernel_rfl

theorem safeGet_oob_empty :
    observeGet [] 0 = some ⟨some (.int 2), some (.int 0), true⟩ := by kernel_rfl

theorem safeGet_ledger (xs : List Val) (i : Int) (r : St) (v : Val)
    (done : runFn EmittedBoundsPhiMod.module 8 EmittedBoundsPhiMod.«safeGet(ptr,i64)»
        [.ptr 0 0, .int i] (oneList xs) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedBoundsPhiMod.module 8 EmittedBoundsPhiMod.«safeGet(ptr,i64)»
    [.ptr 0 0, .int i] (oneList xs) r v (oneList_good xs) done

/-! ### 2. `safeIf` (conditional ARC phi join) -/

structure IfSeen where
  result : Option Obj
  live : List (Obj × Nat)
  freed : Nat
  deriving DecidableEq, Repr

def observeIf (xs : List Val) (x : Int) (cond : Bool) : Except Fault IfSeen :=
  (runFn EmittedBoundsPhiMod.module 16 EmittedBoundsPhiMod.«safeIf(ptr,i64,i1)»
      [.ptr 0 0, .int x, .int (if cond then 1 else 0)] (oneList xs)).map fun (v, s) =>
    let heap := s.mem.filter (·.heap)
    let res := match v with
      | .ptr b 0 => (s.mem[b]?).map (·.obj)
      | _ => none
    ⟨res, (heap.filter (·.live)).map fun b => (b.obj, b.rc), (heap.filter (!·.live)).length⟩

/-- For EVERY list `xs`, EVERY scalar `x`, and BOTH branches of `cond`, the compiler's
    `--memory=arc` IR returns the right list with `rc = 1` and exact freed count (1 on
    `true`, 0 on `false`) — zero leaks and zero premature frees. -/
theorem safeIf_both_branches (xs : List Val) (x : Int) (cond : Bool) :
    observeIf xs x cond =
      .ok (if cond then
          ⟨some (.list (xs ++ [.int x]) false false),
           [(.list (xs ++ [.int x]) false false, 1)], 1⟩
        else
          ⟨some (.list xs false false),
           [(.list xs false false, 1)], 0⟩) := by
  cases cond <;> kernel_rfl

theorem safeIf_ledger (xs : List Val) (x : Int) (cond : Bool) (r : St) (v : Val)
    (done : runFn EmittedBoundsPhiMod.module 16 EmittedBoundsPhiMod.«safeIf(ptr,i64,i1)»
        [.ptr 0 0, .int x, .int (if cond then 1 else 0)] (oneList xs) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedBoundsPhiMod.module 16 EmittedBoundsPhiMod.«safeIf(ptr,i64,i1)»
    [.ptr 0 0, .int x, .int (if cond then 1 else 0)] (oneList xs) r v (oneList_good xs) done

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

theorem main_ledger (r : St) (v : Val)
    (done : runFn EmittedBoundsPhiMod.module 64 EmittedBoundsPhiMod.«main()» [] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedBoundsPhiMod.module 64 EmittedBoundsPhiMod.«main()»
    [] St.empty r v St.empty_good done

end EmittedBoundsAndPhi
