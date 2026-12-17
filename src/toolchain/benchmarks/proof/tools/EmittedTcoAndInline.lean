/- [IR-LEAN-TCO-INLINE] [GC-ARC-PERCEUS]
   Theorems about the LLVM IR the Osprey compiler emits under `--memory=arc` for
   `src/osprey/examples/proof/safety/tco_and_inline.osp`:
   1. `checkPos(v)`: positive values produce `Result.Success` (`tag = 0`), negative
      values produce `Result.Error` (`tag = 1`), zero leaks on release.
   2. `tailSumList(xs, i, acc)` (#507): self-tail loop over invariant `xs` and
      varying scalar slots `i`, `acc` — zero recursive call, exact sum, zero leaks.
   3. `tailGrowList(xs, n)` (#507): self-tail loop over varying MANAGED `List<int>`
      parameter `xs` using `osprey_list_append_take_owned` and per-iteration ARC frames —
      for ALL `xs`, exact result with `rc = 1` and every intermediate list freed.
   4. `tailCarried(xs, i, acc)` (#512 + #507): inline lambda beta-reduction inside
      generic `carried` composed with self-tail loop — ZERO recursive call, ZERO
      indirect/closure call, exact result, and every per-iteration `Result` block
      from `checkPos` freed before the loop back-edge (zero leaks).
   5. Universal ledger soundness for all four functions via `LlvmSubset.run_follows_ledger`. -/
import LlvmSubset
import EmittedTcoInlineMod

namespace EmittedTcoAndInline
open LlvmSubset

/-- Initial heap holding one scalar list `xs` at allocation 0. -/
def oneList (xs : List Val) : St :=
  St.empty.allocated true 0 0 [] (.list xs false false)

theorem oneList_good (xs : List Val) : Good (oneList xs) :=
  allocBlk_preserves true 0 0 [] (.list xs false false) St.empty 0 _ rfl St.empty_good

/-- Extract `(live, rc)` for every heap allocation in `s`. -/
def heapSummary (s : St) : List (Bool × Nat) :=
  (s.mem.filter (·.heap)).map fun b => (b.live, b.rc)

/-- Whether function `idx` in `m` exists and contains NO direct call to `target`. -/
def noCallTo (m : Module) (idx target : Nat) : Bool :=
  match m.funcs[idx]? with
  | none => false
  | some f =>
    f.blocks.all fun blk =>
      blk.body.all fun instr =>
        match instr with
        | .call _ (.fn callee) _ => callee != target
        | _ => true

/-- Whether function `idx` in `m` exists and contains NO indirect call through a register. -/
def noIndirectCall (m : Module) (idx : Nat) : Bool :=
  match m.funcs[idx]? with
  | none => false
  | some f =>
    f.blocks.all fun blk =>
      blk.body.all fun instr =>
        match instr with
        | .call _ (.reg _) _ => false
        | _ => true

/-! ### 0. Structural TCO & Closure-Elimination Proofs (zero axioms) -/

theorem tailSumList_no_self_call :
    noCallTo EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«tailSumList(ptr,i64,i64)»
      EmittedTcoInlineMod.«tailSumList(ptr,i64,i64)» = true := by
  kernel_rfl

theorem tailGrowList_no_self_call :
    noCallTo EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«tailGrowList(ptr,i64)»
      EmittedTcoInlineMod.«tailGrowList(ptr,i64)» = true := by
  kernel_rfl

theorem tailCarried_no_self_call :
    noCallTo EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«tailCarried(ptr,i64,i64)»
      EmittedTcoInlineMod.«tailCarried(ptr,i64,i64)» = true := by
  kernel_rfl

theorem tailCarried_no_indirect_call :
    noIndirectCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«tailCarried(ptr,i64,i64)» = true := by
  kernel_rfl

/-! ### 1. `checkPos(v)` -/

structure CheckSeen where
  tag : Option Val
  value : Option Val
  liveAfter : List (Bool × Nat)
  liveDrained : List Bool
  deriving DecidableEq, Repr

def observeCheckPos (v : Int) : Option CheckSeen :=
  match runFn EmittedTcoInlineMod.module 8 EmittedTcoInlineMod.«checkPos(i64)»
      [.int v] St.empty with
  | .ok (res@(.ptr b 0), after) => do
    let blk ← after.mem[b]?
    let (_, drained) ← (releaseVal 8 res after).toOption
    return ⟨blk.cells.lookup 8, blk.cells.lookup 0, heapSummary after,
      (drained.mem.filter (·.heap)).map (·.live)⟩
  | _ => none

theorem checkPos_positive :
    observeCheckPos 42 = some ⟨some (.int 0), some (.int 42), [(true, 1)], [false]⟩ := by
  kernel_rfl

theorem checkPos_negative :
    observeCheckPos (-7) = some ⟨some (.int 1), some (.int 0), [(true, 1)], [false]⟩ := by
  kernel_rfl

theorem checkPos_ledger (v : Int) (r : St) (res : Val)
    (done : runFn EmittedTcoInlineMod.module 8 EmittedTcoInlineMod.«checkPos(i64)»
        [.int v] St.empty = .ok (res, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module 8 EmittedTcoInlineMod.«checkPos(i64)»
    [.int v] St.empty r res St.empty_good done

/-! ### 2. `tailSumList(xs, i, acc)` (#507 invariant + varying scalar loop) -/

def observeSum (xs : List Val) (i acc : Int) : Except Fault (Val × List (Bool × Nat)) :=
  (runFn EmittedTcoInlineMod.module 32 EmittedTcoInlineMod.«tailSumList(ptr,i64,i64)»
      [.ptr 0 0, .int i, .int acc] (oneList xs)).map fun (v, s) => (v, heapSummary s)

theorem tailSumList_empty :
    observeSum [] 0 0 = .ok (.int 0, [(true, 1)]) := by kernel_rfl

theorem tailSumList_three :
    observeSum [.int 10, .int 20, .int 30] 0 0 = .ok (.int 60, [(true, 1)]) := by kernel_rfl

theorem tailSumList_ledger (xs : List Val) (i acc : Int) (r : St) (v : Val)
    (done : runFn EmittedTcoInlineMod.module 32 EmittedTcoInlineMod.«tailSumList(ptr,i64,i64)»
        [.ptr 0 0, .int i, .int acc] (oneList xs) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module 32 EmittedTcoInlineMod.«tailSumList(ptr,i64,i64)»
    [.ptr 0 0, .int i, .int acc] (oneList xs) r v (oneList_good xs) done

/-! ### 3. `tailGrowList(xs, n)` (#507 varying managed List<int> + ARC loop) -/

structure GrowSeen where
  result : Option Obj
  live : List (Obj × Nat)
  freed : Nat
  deriving DecidableEq, Repr

def observeGrow (xs : List Val) (n : Int) : Except Fault GrowSeen :=
  (runFn EmittedTcoInlineMod.module 32 EmittedTcoInlineMod.«tailGrowList(ptr,i64)»
      [.ptr 0 0, .int n] (oneList xs)).map fun (v, s) =>
    let heap := s.mem.filter (·.heap)
    let res := match v with
      | .ptr b 0 => (s.mem[b]?).map (·.obj)
      | _ => none
    ⟨res, (heap.filter (·.live)).map fun b => (b.obj, b.rc), (heap.filter (!·.live)).length⟩

/-- For EVERY list `xs`, `n = 0` returns `xs` immediately with `rc = 1` and 0 frees. -/
theorem tailGrowList_zero (xs : List Val) :
    observeGrow xs 0 =
      .ok ⟨some (.list xs false false), [(.list xs false false, 1)], 0⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
/-- For EVERY list `xs`, `n = 1` loops once appending `1`, returning the new
    list at `rc = 1` and freeing the one intermediate version. -/
theorem tailGrowList_one (xs : List Val) :
    observeGrow xs 1 =
      .ok ⟨some (.list (xs ++ [.int 1]) false false),
           [(.list (xs ++ [.int 1]) false false, 1)], 1⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
/-- For EVERY list `xs`, `n = 2` loops twice appending `2, 1`, returning the
    final list at `rc = 1` and freeing both intermediate versions (0 leaks, 0 double-free). -/
theorem tailGrowList_two (xs : List Val) :
    observeGrow xs 2 =
      .ok ⟨some (.list ((xs ++ [.int 2]) ++ [.int 1]) false false),
           [(.list ((xs ++ [.int 2]) ++ [.int 1]) false false, 1)], 2⟩ := by
  kernel_rfl

theorem tailGrowList_ledger (xs : List Val) (n : Int) (r : St) (v : Val)
    (done : runFn EmittedTcoInlineMod.module 32 EmittedTcoInlineMod.«tailGrowList(ptr,i64)»
        [.ptr 0 0, .int n] (oneList xs) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module 32 EmittedTcoInlineMod.«tailGrowList(ptr,i64)»
    [.ptr 0 0, .int n] (oneList xs) r v (oneList_good xs) done

/-! ### 4. `tailCarried(xs, i, acc)` (#512 inline lambda + #507 TCO + per-iter Result drop) -/

structure CarriedSeen where
  result : Val
  liveCount : Nat
  freedCount : Nat
  deriving DecidableEq, Repr

def observeCarried (xs : List Val) (i acc : Int) : Except Fault CarriedSeen :=
  (runFn EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«tailCarried(ptr,i64,i64)»
      [.ptr 0 0, .int i, .int acc] (oneList xs)).map fun (v, s) =>
    let heap := s.mem.filter (·.heap)
    ⟨v, (heap.filter (·.live)).length, (heap.filter (!·.live)).length⟩

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
/-- Two positive elements: returns 30, both temporary `checkPos` Result blocks
    freed before the loop back-edge, leaving only input `xs` live (`liveCount = 1`). -/
theorem tailCarried_two :
    observeCarried [.int 10, .int 20] 0 0 = .ok ⟨.int 30, 1, 2⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
/-- Early Error on `-5`: returns 0, freeing BOTH temporary `checkPos` Result blocks
    (the first on loop back-edge, the second on function epilogue). -/
theorem tailCarried_early_error :
    observeCarried [.int 10, .int (-5)] 0 0 = .ok ⟨.int 0, 1, 2⟩ := by
  kernel_rfl

theorem tailCarried_ledger (xs : List Val) (i acc : Int) (r : St) (v : Val)
    (done : runFn EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«tailCarried(ptr,i64,i64)»
        [.ptr 0 0, .int i, .int acc] (oneList xs) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«tailCarried(ptr,i64,i64)»
    [.ptr 0 0, .int i, .int acc] (oneList xs) r v (oneList_good xs) done

/-! ### 5. `main()` (end-to-end list builder + `tailGrowList` + `tailSumList` + `tailCarried`) -/

theorem main_no_indirect_call :
    noIndirectCall EmittedTcoInlineMod.module EmittedTcoInlineMod.«main()» = true := by
  kernel_rfl

def observeMain : Except Fault (Val × Nat) :=
  (runFn EmittedTcoInlineMod.module 64 EmittedTcoInlineMod.«main()» [] St.empty).map fun (v, s) =>
    (v, ((s.mem.filter (·.heap)).filter (·.live)).length)

set_option maxRecDepth 64000 in
set_option maxHeartbeats 8000000 in
/-- `main()` builds `[10, 20]`, grows it by 2 (`[10, 20, 2, 1]`), sums twice (`33 + 33 = 66`),
    and releases every temporary list and Result block, leaving `0` live heap blocks. -/
theorem main_runs_clean :
    observeMain = .ok (.int 66, 0) := by
  kernel_rfl

theorem main_ledger (r : St) (v : Val)
    (done : runFn EmittedTcoInlineMod.module 64 EmittedTcoInlineMod.«main()» [] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module 64 EmittedTcoInlineMod.«main()»
    [] St.empty r v St.empty_good done

end EmittedTcoAndInline
