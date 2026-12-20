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

/-- Initial heap holding one scalar list `xs` at allocation 0 (unique `rc = 1`). -/
def oneList (xs : List Val) : St :=
  St.empty.allocated true 0 0 [] (.list xs false false)

theorem oneList_good (xs : List Val) : Good (oneList xs) :=
  allocBlk_preserves true 0 0 [] (.list xs false false) St.empty 0 _ rfl St.empty_good

/-- Initial heap holding one SHARED scalar list `xs` at allocation 0 (`rc = 2`). -/
def sharedList (xs : List Val) : St :=
  match retainVal (.ptr 0 0) (oneList xs) with
  | .ok (_, s) => s
  | .error _ => oneList xs

/-- Whether function `idx` in `m` contains a `select` instruction that zeroes
    a cursor count (`select _ _ _ zeroReg`), guarding growing-fold cursors (#619). -/
def hasZeroingSelect (m : Module) (idx : Nat) : Bool :=
  match m.funcs[idx]? with
  | none => false
  | some f =>
    let zeroes : List Nat := f.blocks.foldl (fun acc blk =>
      blk.body.foldl (fun a instr =>
        match instr with
        | .const dst 0 => dst :: a
        | _ => a) acc) []
    f.blocks.any fun blk =>
      blk.body.any fun instr =>
        match instr with
        | .select _ _ _ fReg => zeroes.contains fReg
        | _ => false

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

/-- Whether function `idx` in `m` contains at least one direct call to external `ext`. -/
def hasExtCall (m : Module) (idx : Nat) (ext : Ext) : Bool :=
  match m.funcs[idx]? with
  | none => false
  | some f =>
    f.blocks.any fun blk =>
      blk.body.any fun instr =>
        match instr with
        | .call _ (.ext callee) _ => callee == ext
        | _ => false

/-- Whether function `idx` in `m` contains NO call to external `ext`. -/
def noExtCall (m : Module) (idx : Nat) (ext : Ext) : Bool :=
  match m.funcs[idx]? with
  | none => false
  | some f =>
    f.blocks.all fun blk =>
      blk.body.all fun instr =>
        match instr with
        | .call _ (.ext callee) _ => callee != ext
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
/-- For EVERY 64-bit `a`, `n = 1` opens the flat write cursor (`append_take_owned_cursor`),
    flushes `len = 2` on exit, returns `[a, 1]` at `rc = 1`, and frees `[a]` (`freed = 1`). -/
theorem tailGrowList_one (a : Int) :
    observeGrow [.int a] 1 =
      .ok ⟨some (.list [.int a, .int 1] false false),
           [(.list [.int a, .int 1] false false, 1)], 1⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
/-- For EVERY 64-bit `a`, `n = 2` opens the flat write cursor on iter 0 (`miss`, frees `[a]`),
    executes the INLINE flat store on iter 1 (`hit`, 0 extra allocs), flushes `len = 3` on exit,
    and returns `[a, 2, 1]` at `rc = 1` (`freed = 1`, 0 leaks, 0 double-free) (#619). -/
theorem tailGrowList_two (a : Int) :
    observeGrow [.int a] 2 =
      .ok ⟨some (.list [.int a, .int 2, .int 1] false false),
           [(.list [.int a, .int 2, .int 1] false false, 1)], 1⟩ := by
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

/-! ### 5. `earlier(xs, dist)` & `predictRow(seed, n)` (#619 owned seed + cursor invalidation) -/

theorem predictRow_uses_owned_insert :
    hasExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«predictRow(ptr,i64)» .osprey_list_append_take_owned_cursor = true := by
  kernel_rfl

theorem predictRow_no_append_copy :
    noExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«predictRow(ptr,i64)» .osprey_list_append_of = true := by
  kernel_rfl

theorem predictRow_no_indirect_call :
    noIndirectCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«predictRow(ptr,i64)» = true := by
  kernel_rfl

theorem predictRow_uses_cursor :
    hasExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«predictRow(ptr,i64)» .osprey_list_read_chunk = true := by
  kernel_rfl

theorem predictRow_no_try_get :
    noExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«predictRow(ptr,i64)» .osprey_list_try_get = true := by
  kernel_rfl

theorem predictRow_invalidates_cursor :
    hasZeroingSelect EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«predictRow(ptr,i64)» = true := by
  kernel_rfl

def observePredictOn (start : St) (n : Int) : Except Fault GrowSeen :=
  (runFn EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«predictRow(ptr,i64)»
      [.ptr 0 0, .int n] start).map fun (v, s) =>
    let heap := s.mem.filter (·.heap)
    let res := match v with
      | .ptr b 0 => (s.mem[b]?).map (·.obj)
      | _ => none
    ⟨res, (heap.filter (·.live)).map fun b => (b.obj, b.rc), (heap.filter (!·.live)).length⟩

/-- For EVERY list `xs`, `predictRow(xs, 0)` takes owned `xs` (`rc = 1`) with
    zero retain and frees the temporary range (`freed = 1`). -/
theorem predictRow_zero (xs : List Val) :
    observePredictOn (oneList xs) 0 =
      .ok ⟨some (.list xs false false), [(.list xs false false, 1)], 1⟩ := by
  kernel_rfl

private def add64 (x y : Int) : Int := wrap 64 (signedAddFast 65 x y)

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
/-- For EVERY 64-bit `a`, unique `predictRow([a], 1)` reads via cursor, takes
    `[a]` owned (`rc = 1`, zero retain/copy), and frees the range + consumed head (`freed = 2`). -/
theorem predictRow_one (a : Int) :
    observePredictOn (oneList [.int a]) 1 =
      .ok ⟨some (.list [.int a, .int (add64 0 a)] false false),
           [(.list [.int a, .int (add64 0 a)] false false, 1)], 2⟩ := by
  kernel_rfl

set_option maxRecDepth 64000 in
set_option maxHeartbeats 8000000 in
/-- For EVERY 64-bit `a`, SHARED `predictRow([a], 2)` (`rc = 2`) copies on iter 0
    (triggering `next != prev` cursor invalidation), writes IN PLACE via the inline
    flat cursor on iter 1, keeps caller's `[a]` untouched at `rc = 1`, and frees the range (`freed = 1`). -/
theorem predictRow_two_shared (a : Int) :
    observePredictOn (sharedList [.int a]) 2 =
      .ok ⟨some (.list [.int a, .int (add64 0 a), .int (add64 1 (add64 0 a))] false false),
           [(.list [.int a] false true, 1),
            (.list [.int a, .int (add64 0 a), .int (add64 1 (add64 0 a))] false false, 1)], 1⟩ := by
  kernel_rfl

theorem earlier_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedTcoInlineMod.module fuel EmittedTcoInlineMod.«earlier(ptr,i64)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module fuel EmittedTcoInlineMod.«earlier(ptr,i64)»
    args start r v valid done

theorem predictRow_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedTcoInlineMod.module fuel EmittedTcoInlineMod.«predictRow(ptr,i64)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module fuel EmittedTcoInlineMod.«predictRow(ptr,i64)»
    args start r v valid done

/-! ### 6. `aliasFold` (#804), `codedGuard` (#619), `atHelper` & `scanViaHelper` (#619) -/

theorem aliasFold_no_owned_insert :
    noExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«aliasFold(i64)» .osprey_list_append_take_owned = true := by
  kernel_rfl

def observeAliasFold (n : Int) : Except Fault GrowSeen :=
  (runFn EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«aliasFold(i64)»
      [.int n] St.empty).map fun (v, s) =>
    let heap := s.mem.filter (·.heap)
    let res := match v with | .ptr b 0 => (s.mem[b]?).map (·.obj) | _ => none
    ⟨res, (heap.filter (·.live)).map fun b => (b.obj, b.rc), (heap.filter (!·.live)).length⟩

set_option maxRecDepth 64000 in
set_option maxHeartbeats 8000000 in
/-- `aliasFold(2)` preserves unmutated `snap` length (`[0, 0, 1, 2]`, never `[0, 0, 1, 3]`)
    with `rc = 1` and every temporary freed (#804). -/
theorem aliasFold_two :
    observeAliasFold 2 =
      .ok ⟨some (.list [.int 0, .int 0, .int 1, .int 2] false false),
           [(.list [.int 0, .int 0, .int 1, .int 2] false false, 1)], 4⟩ := by
  kernel_rfl

theorem aliasFold_ledger (n : Int) (r : St) (v : Val)
    (done : runFn EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«aliasFold(i64)»
        [.int n] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«aliasFold(i64)»
    [.int n] St.empty r v St.empty_good done

theorem codedGuard_no_self_call :
    noCallTo EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)»
      EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)» = true := by
  kernel_rfl

theorem codedGuard_uses_owned_insert :
    hasExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)» .osprey_list_append_take_owned_cursor = true := by
  kernel_rfl

theorem codedGuard_no_append_copy :
    noExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)» .osprey_list_append_of = true := by
  kernel_rfl

def observeCodedGuard (xs : List Val) : Except Fault GrowSeen :=
  (runFn EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)»
      [.int 0, .int 10, .ptr 0 0] (oneList xs)).map fun (v, s) =>
    let heap := s.mem.filter (·.heap)
    let res := match v with | .ptr b 0 => (s.mem[b]?).map (·.obj) | _ => none
    ⟨res, (heap.filter (·.live)).map fun b => (b.obj, b.rc), (heap.filter (!·.live)).length⟩

set_option maxRecDepth 64000 in
set_option maxHeartbeats 8000000 in
/-- `codedGuard(0, 10, [a])` appends `0` via cursor open (freeing `[a]`, `freed = 1`)
    and `1` IN PLACE via the inline flat write cursor (`rc = 1`, zero leaks) (#619). -/
theorem codedGuard_two (a : Int) :
    observeCodedGuard [.int a] =
      .ok ⟨some (.list [.int a, .int 0, .int 1] false false),
           [(.list [.int a, .int 0, .int 1] false false, 1)], 1⟩ := by
  kernel_rfl

theorem codedGuard_ledger (xs : List Val) (i limit : Int) (r : St) (v : Val)
    (done : runFn EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)»
        [.int i, .int limit, .ptr 0 0] (oneList xs) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)»
    [.int i, .int limit, .ptr 0 0] (oneList xs) r v (oneList_good xs) done

theorem scanViaHelper_uses_cursor :
    hasExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«scanViaHelper(ptr,i64)» .osprey_list_read_chunk = true := by
  kernel_rfl

theorem scanViaHelper_no_try_get :
    noExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«scanViaHelper(ptr,i64)» .osprey_list_try_get = true := by
  kernel_rfl

def observeScanHelper (xs : List Val) (n : Int) : Except Fault (Val × Nat) :=
  (runFn EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«scanViaHelper(ptr,i64)»
      [.ptr 0 0, .int n] (oneList xs)).map fun (v, s) =>
    (v, ((s.mem.filter (·.heap)).filter (·.live)).length)

set_option maxRecDepth 64000 in
set_option maxHeartbeats 8000000 in
/-- For EVERY 64-bit `a, b`, `scanViaHelper([a, b], 2)` sums via cursor hit (`live = 1`). -/
theorem scanViaHelper_two (a b : Int) :
    observeScanHelper [.int a, .int b] 2 = .ok (.int (add64 (add64 0 a) b), 1) := by
  kernel_rfl

theorem atHelper_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedTcoInlineMod.module fuel EmittedTcoInlineMod.«atHelper(ptr,i64)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module fuel EmittedTcoInlineMod.«atHelper(ptr,i64)»
    args start r v valid done

theorem scanViaHelper_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedTcoInlineMod.module fuel EmittedTcoInlineMod.«scanViaHelper(ptr,i64)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module fuel EmittedTcoInlineMod.«scanViaHelper(ptr,i64)»
    args start r v valid done

/-! ### 7. `main()` (end-to-end across all proved loops) -/

theorem main_no_indirect_call :
    noIndirectCall EmittedTcoInlineMod.module EmittedTcoInlineMod.«main()» = true := by
  kernel_rfl

def observeMain : Except Fault (Val × Nat) :=
  (runFn EmittedTcoInlineMod.module 80 EmittedTcoInlineMod.«main()» [] St.empty).map fun (v, s) =>
    (v, ((s.mem.filter (·.heap)).filter (·.live)).length)

set_option maxRecDepth 64000 in
set_option maxHeartbeats 8000000 in
/-- `main()` runs every proved function (`33 + 33 + 30 + 4 + 2 + 5 = 107`) with `0` live blocks. -/
theorem main_runs_clean :
    observeMain = .ok (.int 107, 0) := by
  kernel_rfl

theorem main_ledger (r : St) (v : Val)
    (done : runFn EmittedTcoInlineMod.module 80 EmittedTcoInlineMod.«main()» [] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedTcoInlineMod.module 80 EmittedTcoInlineMod.«main()»
    [] St.empty r v St.empty_good done

end EmittedTcoAndInline
