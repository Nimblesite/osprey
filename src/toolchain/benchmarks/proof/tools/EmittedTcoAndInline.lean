/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-TCO-INLINE] [GC-ARC-PERCEUS]
   Theorems about the LLVM IR the Osprey compiler emits under `--memory=arc` for
   `src/osprey/examples/proof/safety/tco_and_inline.osp`:
   1. `checkPos(v)`: run on two numbers only, `42` (`Result.Success`, `tag = 0`) and `-7`
      (`Result.Error`, `tag = 1`), with no block left after release. No other value is covered.
   2. `tailSumList(xs, i, acc)` (#507): self-tail loop over invariant `xs` and
      varying scalar slots `i`, `acc` — zero recursive call. It is run on two lists only, the
      empty one and `[10, 20, 30]`: the sum and the freed blocks are shown for those two.
   3. `tailGrowList(xs, n)` (#507): self-tail loop over varying MANAGED `List<int>`
      parameter `xs` using `osprey_list_append_take_owned` and per-iteration ARC frames —
      NOT for all lists. For every `xs` only `n = 0` is covered, where the loop never runs.
      With the loop running, the list has one element (any 64-bit value) and `n` is 1 or 2.
   4. `tailCarried(xs, i, acc)` (#512 + #507): inline lambda beta-reduction inside
      generic `carried` composed with self-tail loop — ZERO recursive call, ZERO
      indirect/closure call. The result and the freed `Result` blocks are shown on chosen
      lists only (`tailCarried_two`, `tailCarried_early_error`).

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_alloc_tagged`, `osp_mem_boot`,
   `osp_prof_boot`, `osp_release`, `osp_retain`, `osprey_list_append_take`, `osprey_list_append_take_owned_cursor`,
   `osprey_list_builder_new_of`, `osprey_list_builder_push_borrowed`, `osprey_list_builder_seal`,
   `osprey_list_empty`, `osprey_list_length`, `osprey_list_read_chunk`, `osprey_list_try_get`) does what
   `LlvmSubset` says it does (`LlvmSubset/Runtime.lean` and the files beside it). `_test_gate_runtime-table` tests
   that description against the C runtime on scripted calls, and is not known to cover every call listed here. No
   theorem ties the description to the runtime.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedTcoInlineMod

namespace EmittedTcoAndInline
open LlvmSubset

/-- Initial heap holding one scalar list `xs` at allocation 0 (unique `rc = 1`). -/
def oneList (xs : List Val) : St :=
  St.empty.allocated true 0 0 [] (.list xs false false)

/-- One list with one owner that a loop has grown before: its elements lie in one
    run of 64 slots, the only kind of list the runtime opens a write cursor on. -/
def runList (xs : List Val) : St :=
  St.empty.allocated true 0 64 [] (.list xs false false)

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

-- WEAK: it only repeats the code.
theorem tailSumList_no_self_call :
    noCallTo EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«tailSumList(ptr,i64,i64)»
      EmittedTcoInlineMod.«tailSumList(ptr,i64,i64)» = true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem tailGrowList_no_self_call :
    noCallTo EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«tailGrowList(ptr,i64)»
      EmittedTcoInlineMod.«tailGrowList(ptr,i64)» = true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem tailCarried_no_self_call :
    noCallTo EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«tailCarried(ptr,i64,i64)»
      EmittedTcoInlineMod.«tailCarried(ptr,i64,i64)» = true := by
  kernel_rfl

-- WEAK: it only repeats the code.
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

-- WEAK: it only repeats the code.
theorem checkPos_positive :
    observeCheckPos 42 = some ⟨some (.int 0), some (.int 42), [(true, 1)], [false]⟩ := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem checkPos_negative :
    observeCheckPos (-7) = some ⟨some (.int 1), some (.int 0), [(true, 1)], [false]⟩ := by
  kernel_rfl

/-! ### 2. `tailSumList(xs, i, acc)` (#507 invariant + varying scalar loop) -/

def observeSum (xs : List Val) (i acc : Int) : Except Fault (Val × List (Bool × Nat)) :=
  (runFn EmittedTcoInlineMod.module 32 EmittedTcoInlineMod.«tailSumList(ptr,i64,i64)»
      [.ptr 0 0, .int i, .int acc] (oneList xs)).map fun (v, s) => (v, heapSummary s)

-- WEAK: it only repeats the code.
theorem tailSumList_empty :
    observeSum [] 0 0 = .ok (.int 0, [(true, 1)]) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tailSumList_three :
    observeSum [.int 10, .int 20, .int 30] 0 0 = .ok (.int 60, [(true, 1)]) := by kernel_rfl

/-! ### 3. `tailGrowList(xs, n)` (#507 varying managed List<int> + ARC loop) -/

structure GrowSeen where
  result : Option Obj
  live : List (Obj × Nat)
  freed : Nat
  deriving DecidableEq, Repr

def observeGrow (start : St) (n : Int) : Except Fault GrowSeen :=
  (runFn EmittedTcoInlineMod.module 32 EmittedTcoInlineMod.«tailGrowList(ptr,i64)»
      [.ptr 0 0, .int n] start).map fun (v, s) =>
    let heap := s.mem.filter (·.heap)
    let res := match v with
      | .ptr b 0 => (s.mem[b]?).map (·.obj)
      | _ => none
    ⟨res, (heap.filter (·.live)).map fun b => (b.obj, b.rc), (heap.filter (!·.live)).length⟩

-- WEAK: it only checks picked inputs.
/-- For EVERY list `xs`, `n = 0` returns `xs` immediately with `rc = 1` and 0 frees. -/
theorem tailGrowList_zero (xs : List Val) :
    observeGrow (oneList xs) 0 =
      .ok ⟨some (.list xs false false), [(.list xs false false, 1)], 0⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
-- WEAK: it only checks picked inputs.
/-- For EVERY 64-bit `a`, `n = 1` appends through `append_take_owned_cursor`, which fills the list in place
    because it has one owner ([BUILTIN-LIST-APPEND]): `[a, 1]` at `rc = 1`, the same block, nothing freed. -/
theorem tailGrowList_one (a : Int) :
    observeGrow (oneList [.int a]) 1 =
      .ok ⟨some (.list [.int a, .int 1] false false),
           [(.list [.int a, .int 1] false false, 1)], 0⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
-- WEAK: it only checks picked inputs.
/-- For EVERY 64-bit `a` in a run of slots with room, `n = 2` fills the run in place on iter 0 and opens the
    flat write cursor on it (`miss`), executes the INLINE flat store on iter 1 (`hit`, 0 extra allocs),
    flushes `len = 3` on exit, and returns `[a, 2, 1]` at `rc = 1`: the same block, nothing freed, 0 leaks,
    0 double-free ([BUILTIN-LIST-APPEND], #619). -/
theorem tailGrowList_two (a : Int) :
    observeGrow (runList [.int a]) 2 =
      .ok ⟨some (.list [.int a, .int 2, .int 1] false false),
           [(.list [.int a, .int 2, .int 1] false false, 1)], 0⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
-- WEAK: it only checks picked inputs.
/-- The runtime opens no write cursor on a list it keeps in its trie, so there iter 1 calls the append
    again. Both appends fill the list in place, because it has one owner ([BUILTIN-LIST-APPEND]): the same
    block, nothing freed. -/
theorem tailGrowList_two_trie (a : Int) :
    observeGrow (oneList [.int a]) 2 =
      .ok ⟨some (.list [.int a, .int 2, .int 1] false false),
           [(.list [.int a, .int 2, .int 1] false false, 1)], 0⟩ := by
  kernel_rfl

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
-- WEAK: it only checks picked inputs.
/-- Two positive elements: returns 30, both temporary `checkPos` Result blocks
    freed before the loop back-edge, leaving only input `xs` live (`liveCount = 1`). -/
theorem tailCarried_two :
    observeCarried [.int 10, .int 20] 0 0 = .ok ⟨.int 30, 1, 2⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
-- WEAK: it only checks picked inputs.
/-- Early Error on `-5`: returns 0, freeing BOTH temporary `checkPos` Result blocks
    (the first on loop back-edge, the second on function epilogue). -/
theorem tailCarried_early_error :
    observeCarried [.int 10, .int (-5)] 0 0 = .ok ⟨.int 0, 1, 2⟩ := by
  kernel_rfl

/-! ### 5. `earlier(xs, dist)` & `predictRow(seed, n)` (#619 owned seed + cursor invalidation) -/

-- WEAK: it only repeats the code.
theorem predictRow_uses_owned_insert :
    hasExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«predictRow(ptr,i64)» .osprey_list_append_take_owned_cursor = true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem predictRow_no_append_copy :
    noExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«predictRow(ptr,i64)» .osprey_list_append_of = true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem predictRow_no_indirect_call :
    noIndirectCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«predictRow(ptr,i64)» = true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem predictRow_uses_cursor :
    hasExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«predictRow(ptr,i64)» .osprey_list_read_chunk = true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem predictRow_no_try_get :
    noExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«predictRow(ptr,i64)» .osprey_list_try_get = true := by
  kernel_rfl

-- WEAK: it only repeats the code.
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

-- WEAK: it only checks picked inputs.
/-- For EVERY list `xs`, `predictRow(xs, 0)` takes owned `xs` (`rc = 1`) with
    zero retain and frees the temporary range (`freed = 1`). -/
theorem predictRow_zero (xs : List Val) :
    observePredictOn (oneList xs) 0 =
      .ok ⟨some (.list xs false false), [(.list xs false false, 1)], 1⟩ := by
  kernel_rfl

private def add64 (x y : Int) : Int := wrap 64 (signedAddFast 65 x y)

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
-- WEAK: it only checks picked inputs.
/-- For EVERY 64-bit `a`, unique `predictRow([a], 1)` reads via cursor, takes `[a]` owned (`rc = 1`, zero
    retain/copy), fills it in place ([BUILTIN-LIST-APPEND]) and frees the range (`freed = 1`). -/
theorem predictRow_one (a : Int) :
    observePredictOn (oneList [.int a]) 1 =
      .ok ⟨some (.list [.int a, .int (add64 0 a)] false false),
           [(.list [.int a, .int (add64 0 a)] false false, 1)], 1⟩ := by
  kernel_rfl

set_option maxRecDepth 64000 in
set_option maxHeartbeats 8000000 in
-- WEAK: it only checks picked inputs.
/-- For EVERY 64-bit `a`, SHARED `predictRow([a], 2)` (`rc = 2`) copies on iter 0
    (triggering `next != prev` cursor invalidation) into a list the runtime keeps in its
    trie, so iter 1 calls the append again, which fills iter 0's copy in place: it has one owner
    ([BUILTIN-LIST-APPEND]). The caller's `[a]` stays untouched at `rc = 1`; only the range is freed
    (`freed = 1`). -/
theorem predictRow_two_shared (a : Int) :
    observePredictOn (sharedList [.int a]) 2 =
      .ok ⟨some (.list [.int a, .int (add64 0 a), .int (add64 1 (add64 0 a))] false false),
           [(.list [.int a] false true, 1),
            (.list [.int a, .int (add64 0 a), .int (add64 1 (add64 0 a))] false false, 1)], 1⟩ := by
  kernel_rfl

/-! ### 6. `aliasFold` (#804), `codedGuard` (#619), `atHelper` & `scanViaHelper` (#619) -/

-- WEAK: it only repeats the code.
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
-- WEAK: it only checks picked inputs.
/-- `aliasFold(2)` preserves unmutated `snap` length (`[0, 0, 1, 2]`, never `[0, 0, 1, 3]`)
    with `rc = 1` and every temporary freed (#804): two blocks, since an append to a list with one owner
    fills it in place ([BUILTIN-LIST-APPEND]). -/
theorem aliasFold_two :
    observeAliasFold 2 =
      .ok ⟨some (.list [.int 0, .int 0, .int 1, .int 2] false false),
           [(.list [.int 0, .int 0, .int 1, .int 2] false false, 1)], 2⟩ := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem codedGuard_no_self_call :
    noCallTo EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)»
      EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)» = true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem codedGuard_uses_owned_insert :
    hasExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)» .osprey_list_append_take_owned_cursor = true := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem codedGuard_no_append_copy :
    noExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)» .osprey_list_append_of = true := by
  kernel_rfl

def observeCodedGuard (start : St) : Except Fault GrowSeen :=
  (runFn EmittedTcoInlineMod.module 48 EmittedTcoInlineMod.«codedGuard(i64,i64,ptr)»
      [.int 0, .int 10, .ptr 0 0] start).map fun (v, s) =>
    let heap := s.mem.filter (·.heap)
    let res := match v with | .ptr b 0 => (s.mem[b]?).map (·.obj) | _ => none
    ⟨res, (heap.filter (·.live)).map fun b => (b.obj, b.rc), (heap.filter (!·.live)).length⟩

set_option maxRecDepth 64000 in
set_option maxHeartbeats 8000000 in
-- WEAK: it only checks picked inputs.
/-- With `a` in a run of slots with room, `codedGuard(0, 10, [a])` appends `0` in place and opens the cursor on
    the same block, then appends `1` IN PLACE via the inline flat write cursor (`rc = 1`, nothing freed, zero
    leaks) ([BUILTIN-LIST-APPEND], #619). -/
theorem codedGuard_two (a : Int) :
    observeCodedGuard (runList [.int a]) =
      .ok ⟨some (.list [.int a, .int 0, .int 1] false false),
           [(.list [.int a, .int 0, .int 1] false false, 1)], 0⟩ := by
  kernel_rfl

-- WEAK: it only repeats the code.
theorem scanViaHelper_uses_cursor :
    hasExtCall EmittedTcoInlineMod.module
      EmittedTcoInlineMod.«scanViaHelper(ptr,i64)» .osprey_list_read_chunk = true := by
  kernel_rfl

-- WEAK: it only repeats the code.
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
-- WEAK: it only checks picked inputs.
/-- For EVERY 64-bit `a, b`, `scanViaHelper([a, b], 2)` sums via cursor hit (`live = 1`). -/
theorem scanViaHelper_two (a b : Int) :
    observeScanHelper [.int a, .int b] 2 = .ok (.int (add64 (add64 0 a) b), 1) := by
  kernel_rfl

/-- Result of a list reader and the blocks live after it. -/
def observeReader (idx : Nat) (xs : List Val) (n : Int) : Except Fault (Val × List (Bool × Nat)) :=
  (runFn EmittedTcoInlineMod.module 48 idx [.ptr 0 0, .int n] (oneList xs)).map fun (v, s) =>
    (v, heapSummary s)

-- WEAK: it only checks picked inputs.
/-- For EVERY 64-bit `a, b`: `atHelper([a, b], 1)` reads `b`; an index past the
    end or below zero reads `0`. The list is untouched. -/
theorem atHelper_cases (a b : Int) :
    observeReader EmittedTcoInlineMod.«atHelper(ptr,i64)» [.int a, .int b] 1 = .ok (.int b, [(true, 1)]) ∧
    observeReader EmittedTcoInlineMod.«atHelper(ptr,i64)» [.int a, .int b] 2 = .ok (.int 0, [(true, 1)]) ∧
    observeReader EmittedTcoInlineMod.«atHelper(ptr,i64)» [.int a, .int b] (-1) = .ok (.int 0, [(true, 1)]) := by
  refine ⟨?_, ?_, ?_⟩ <;> kernel_rfl

-- WEAK: it only checks picked inputs.
/-- For EVERY 64-bit `a, b`: `earlier([a, b], dist)` reads `dist` places back from
    the end: `b` at 1, `a` at 2, and `0` past either end. -/
theorem earlier_cases (a b : Int) :
    observeReader EmittedTcoInlineMod.«earlier(ptr,i64)» [.int a, .int b] 1 = .ok (.int b, [(true, 1)]) ∧
    observeReader EmittedTcoInlineMod.«earlier(ptr,i64)» [.int a, .int b] 2 = .ok (.int a, [(true, 1)]) ∧
    observeReader EmittedTcoInlineMod.«earlier(ptr,i64)» [.int a, .int b] 3 = .ok (.int 0, [(true, 1)]) ∧
    observeReader EmittedTcoInlineMod.«earlier(ptr,i64)» [.int a, .int b] 0 = .ok (.int 0, [(true, 1)]) := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-! ### 7. `main()` (end-to-end across all proved loops) -/

-- WEAK: it only repeats the code.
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

end EmittedTcoAndInline
