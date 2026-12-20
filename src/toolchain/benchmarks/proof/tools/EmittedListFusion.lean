/- [IR-LEAN-LIST-FUSION] [OPT-FOLD-FILTER-FUSION] [OPT-FOLD-MAP-FUSION]
   [OPT-FILTER-LENGTH-FUSION] [OPT-LOOP-RECORD-SPLIT] (#565)
   Theorems about the LLVM IR the Osprey compiler emits under `--memory=arc` for
   `src/osprey/examples/proof/safety/list_fusion.osp`, proving all three list
   fusions, chained map+filter fusion, and record-split map+fold fusion:
   1. `sumFiltered`, `sumMapped`, `sumChain`, `countFiltered`: zero calls to
      `osp_alloc` or any `osprey_list_builder_*` / `osprey_list_append_*`
      external anywhere in the function; zero heap allocations at runtime.
   2. `tallyMapped$fold0$split`: zero list-builder calls, zero `osp_alloc` in
      any loop block, allocating the `Tally` record once on loop exit.
   3. Universal `∀` execution theorems over arbitrary 64-bit list elements and
      thresholds, plus boundary witnesses for both kept and dropped elements.
   4. `main()` exercises every fused function and returns 55 with zero live heap
      blocks.
   5. Universal ownership-ledger soundness for all 8 emitted functions. -/
import LlvmSubset
import EmittedListFusionMod

namespace EmittedListFusion
open LlvmSubset

/-- Initial heap holding one scalar list `xs` at allocation 0 (`rc = 1`). -/
def oneList (xs : List Val) : St :=
  St.empty.allocated true 0 0 [] (.list xs false false)

theorem oneList_good (xs : List Val) : Good (oneList xs) :=
  allocBlk_preserves true 0 0 [] (.list xs false false) St.empty 0 _ rfl St.empty_good

private def add64 (x y : Int) : Int := wrap 64 (signedAddFast 65 x y)
private def mul64 (x y : Int) : Int := wrap 64 (x * y)

def wordAt (off : Nat) : List (Nat × Val) → Option Val
  | [] => none
  | (offset, v) :: rest => if Nat.beq offset off then some v else wordAt off rest

def allocCount (s : St) : Nat := (s.mem.filter (·.heap)).length

def liveRcs (s : St) : List Nat := ((s.mem.filter (·.heap)).filter (·.live)).map (·.rc)

def runAt (idx : Nat) (start : St) (args : List Val) : Except Fault (Val × St) :=
  runFn EmittedListFusionMod.module 96 idx args start

def observeInt (idx : Nat) (start : St) (args : List Val) :
    Except Fault (Val × Nat × List Nat) :=
  (runAt idx start args).map fun (v, s) => (v, allocCount s - allocCount start, liveRcs s)

structure SeenTally where
  hits : Option Val
  sum : Option Val
  allocs : Nat
  live : List Nat
  deriving DecidableEq, Repr

def observeTally (idx : Nat) (start : St) (args : List Val) : Except Fault SeenTally :=
  match runAt idx start args with
  | .ok (.ptr b 0, s) =>
      match getBlk s.mem b with
      | some blk =>
          .ok ⟨wordAt 8 blk.cells, wordAt 16 blk.cells,
            allocCount s - allocCount start, liveRcs s⟩
      | none => .error .badPointer
  | .ok _ => .error .badPointer
  | .error e => .error e

/-! ### Structural zero-builder / zero-loop-allocation checks -/

def listBuilderExts : List Ext :=
  [.osprey_list_builder_new_of, .osprey_list_builder_push_borrowed,
   .osprey_list_builder_push_of, .osprey_list_builder_seal,
   .osprey_list_append_of, .osprey_list_append_take,
   .osprey_list_append_take_owned, .osprey_list_append_take_owned_cursor]

def allocAndBuilderExts : List Ext :=
  .osp_alloc :: .osp_alloc_tagged :: .osp_alloc_tagged_noinit :: listBuilderExts

def nexts : Term → List Nat
  | .ret _ => []
  | .br target _ => [target]
  | .condBr _ t _ f _ => [t, f]
  | .switch _ d _ cases => d :: cases.map fun (_, target, _) => target
  | .unreachable => []

def blkCallsAny (blk : Block) (exts : List Ext) : Bool :=
  blk.body.any fun
    | .call _ (.ext e) _ => exts.any (· == e)
    | _ => false

def blockAt : List Block → Nat → Option Block
  | [], _ => none
  | blk :: _, 0 => some blk
  | _ :: rest, b + 1 => blockAt rest b

/-- Starting at block `idx`, every path terminates at `ret`/`unreachable`
    within `fuel` hops using only strictly forward edges (`s > idx`), proving
    `idx` can never reach any back-edge and therefore lies outside every loop. -/
def exitsAcyclic (f : Func) : Nat → Nat → Bool
  | 0, _ => false
  | fuel + 1, idx =>
    match blockAt f.blocks idx with
    | none => false
    | some blk =>
      match nexts blk.term with
      | [] => true
      | succs => succs.all fun s => !Nat.ble s idx && exitsAcyclic f fuel s

def funcFreeOf (f : Func) (exts : List Ext) : Bool :=
  f.blocks.all fun blk => !blkCallsAny blk exts

def loopsFreeOfAux (f : Func) (exts : List Ext) (idx : Nat) : List Block → Bool
  | [] => true
  | blk :: rest =>
    (!blkCallsAny blk exts || exitsAcyclic f 12 idx) && loopsFreeOfAux f exts (idx + 1) rest

def loopsFreeOf (f : Func) (exts : List Ext) : Bool :=
  loopsFreeOfAux f exts 0 f.blocks

/-- None of the 4 scalar fused functions allocates heap memory or touches a list
    builder anywhere in its emitted LLVM IR. -/
theorem scalar_fusions_zero_alloc_and_builder :
    funcFreeOf EmittedListFusionMod.fn0 allocAndBuilderExts = true ∧
    funcFreeOf EmittedListFusionMod.fn1 allocAndBuilderExts = true ∧
    funcFreeOf EmittedListFusionMod.fn2 allocAndBuilderExts = true ∧
    funcFreeOf EmittedListFusionMod.fn3 allocAndBuilderExts = true := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-- `tallyMapped`, `tallyMapped$fold0`, and `tallyMapped$fold0$split` never
    build an intermediate list, and `tallyMapped$fold0$split` never allocates
    inside any loop block. -/
theorem tally_fusion_zero_builder_and_loop_alloc :
    funcFreeOf EmittedListFusionMod.fn4 listBuilderExts = true ∧
    funcFreeOf EmittedListFusionMod.fn5 listBuilderExts = true ∧
    funcFreeOf EmittedListFusionMod.fn6 listBuilderExts = true ∧
    loopsFreeOf EmittedListFusionMod.fn6 [.osp_alloc, .osp_alloc_tagged] = true := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-! ### 1. `sumFiltered` ([OPT-FOLD-FILTER-FUSION]) -/

/-- For EVERY 64-bit threshold `lo`: folding a filtered empty list returns 0 with 0 allocs. -/
theorem sumFiltered_empty (lo : Int) :
    observeInt EmittedListFusionMod.«sumFiltered(ptr,i64)» (oneList []) [.ptr 0 0, .int lo] =
      .ok (.int 0, 0, [1]) := by
  kernel_rfl

/-- Concrete keep/drop/boundary witnesses (`<= lo` dropped, `> lo` summed), 0 allocs. -/
theorem sumFiltered_cases :
    observeInt EmittedListFusionMod.«sumFiltered(ptr,i64)»
        (oneList [.int 2, .int 5, .int 3, .int 8]) [.ptr 0 0, .int 3] = .ok (.int 13, 0, [1]) ∧
    observeInt EmittedListFusionMod.«sumFiltered(ptr,i64)»
        (oneList [.int (-5), .int 0, .int 3]) [.ptr 0 0, .int 3] = .ok (.int 0, 0, [1]) := by
  refine ⟨?_, ?_⟩ <;> kernel_rfl

/-! ### 2. `sumMapped` ([OPT-FOLD-MAP-FUSION]) -/

theorem sumMapped_empty :
    observeInt EmittedListFusionMod.«sumMapped(ptr)» (oneList []) [.ptr 0 0] =
      .ok (.int 0, 0, [1]) := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
/-- For EVERY 64-bit `p`, `q`: `sumMapped([p, q])` computes
    `(3*p + 1) + (3*q + 1)` (mod 2^64) in one pass with 0 heap allocations. -/
theorem sumMapped_two (p q : Int) :
    observeInt EmittedListFusionMod.«sumMapped(ptr)» (oneList [.int p, .int q]) [.ptr 0 0] =
      .ok (.int (add64 (add64 0 (add64 (mul64 p 3) 1)) (add64 (mul64 q 3) 1)), 0, [1]) := by
  kernel_rfl

/-! ### 3. `sumChain` ([OPT-FOLD-MAP-FUSION] + [OPT-FOLD-FILTER-FUSION]) -/

/-- For EVERY 64-bit threshold `lo`: chained map+filter over empty list returns 0, 0 allocs. -/
theorem sumChain_empty (lo : Int) :
    observeInt EmittedListFusionMod.«sumChain(ptr,i64)» (oneList []) [.ptr 0 0, .int lo] =
      .ok (.int 0, 0, [1]) := by
  kernel_rfl

/-- Chained filter (`> 3`) then map (`* 2`) then sum over `[2, 5, 3, 6]` = `(5*2)+(6*2) = 22`, 0 allocs. -/
theorem sumChain_cases :
    observeInt EmittedListFusionMod.«sumChain(ptr,i64)»
        (oneList [.int 2, .int 5, .int 3, .int 6]) [.ptr 0 0, .int 3] = .ok (.int 22, 0, [1]) ∧
    observeInt EmittedListFusionMod.«sumChain(ptr,i64)»
        (oneList [.int 1, .int 3]) [.ptr 0 0, .int 3] = .ok (.int 0, 0, [1]) := by
  refine ⟨?_, ?_⟩ <;> kernel_rfl

/-! ### 4. `countFiltered` ([OPT-FILTER-LENGTH-FUSION]) -/

/-- For EVERY 64-bit threshold `lo`: counting a filtered empty list returns 0, 0 allocs. -/
theorem countFiltered_empty (lo : Int) :
    observeInt EmittedListFusionMod.«countFiltered(ptr,i64)» (oneList []) [.ptr 0 0, .int lo] =
      .ok (.int 0, 0, [1]) := by
  kernel_rfl

/-- Concrete keep/drop/boundary witnesses for `listLength(filterList(..))`, 0 allocs. -/
theorem countFiltered_cases :
    observeInt EmittedListFusionMod.«countFiltered(ptr,i64)»
        (oneList [.int 2, .int 5, .int 3, .int 8]) [.ptr 0 0, .int 3] = .ok (.int 2, 0, [1]) ∧
    observeInt EmittedListFusionMod.«countFiltered(ptr,i64)»
        (oneList [.int (-1), .int 3]) [.ptr 0 0, .int 3] = .ok (.int 0, 0, [1]) := by
  refine ⟨?_, ?_⟩ <;> kernel_rfl

/-! ### 5. `tallyMapped` ([OPT-FOLD-MAP-FUSION] + [OPT-LOOP-RECORD-SPLIT]) -/

/-- For EVERY starting `h`, `s`: empty run builds the unchanged `Tally` once on exit. -/
theorem tallyMappedSplit_empty (h s : Int) :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList []) [.ptr 0 0, .int 0, .int 0, .int h, .int s] =
      .ok ⟨some (.int h), some (.int s), 1, [1, 1]⟩ := by
  kernel_rfl

/-- Concrete empty-run witness for fast cross-backend kernel replay (#805). -/
theorem tallyMappedSplit_empty_concrete :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList []) [.ptr 0 0, .int 0, .int 0, .int 4, .int 9] =
      .ok ⟨some (.int 4), some (.int 9), 1, [1, 1]⟩ := by
  kernel_rfl

/-- For EVERY 64-bit `p`: `tallyMapped$fold0$split([p])` computes
    `hits = 1, sum = 2*p` with exactly 1 allocation (the exit record). -/
theorem tallyMappedSplit_one (p : Int) :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList [.int p]) [.ptr 0 0, .int 0, .int 1, .int 0, .int 0] =
      .ok ⟨some (.int 1), some (.int (add64 0 (mul64 p 2))), 1, [1, 1]⟩ := by
  kernel_rfl

/-- Concrete one-element witness for fast cross-backend kernel replay (#805). -/
theorem tallyMappedSplit_one_concrete :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList [.int 5]) [.ptr 0 0, .int 0, .int 1, .int 0, .int 0] =
      .ok ⟨some (.int 1), some (.int 10), 1, [1, 1]⟩ := by
  kernel_rfl

/-- Concrete two-element witness for `tallyMapped$fold0$split([3, 7])` = `Tally { 2, 20 }`, 1 alloc. -/
theorem tallyMappedSplit_two_concrete :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList [.int 3, .int 7]) [.ptr 0 0, .int 0, .int 2, .int 0, .int 0] =
      .ok ⟨some (.int 2), some (.int 20), 1, [1, 1]⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
/-- For EVERY 64-bit `p`, `q`: `tallyMapped$fold0$split([p, q])` computes
    `hits = 2, sum = (2*p) + (2*q)` with exactly 1 allocation (the exit record).
    Verified by Lean's kernel on every run and mutant check. -/
theorem tallyMappedSplit_two (p q : Int) :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList [.int p, .int q]) [.ptr 0 0, .int 0, .int 2, .int 0, .int 0] =
      .ok ⟨some (.int 2), some (.int (add64 (add64 0 (mul64 p 2)) (mul64 q 2))), 1, [1, 1]⟩ := by
  kernel_rfl

/-- `tallyMapped([2, 5])` returns `Tally { hits: 2, sum: 14 }` with 2 allocations
    (seed + exit record; seed freed before return). -/
theorem tallyMapped_two :
    observeTally EmittedListFusionMod.«tallyMapped(ptr)»
        (oneList [.int 2, .int 5]) [.ptr 0 0] =
      .ok ⟨some (.int 2), some (.int 14), 2, [1, 1]⟩ := by
  kernel_rfl

/-! ### 6. `main()` (all five fused pipelines in one run) -/

/-- `main()` runs all five fused functions on `[2, 5]`, returns `5 + 23 + 10 + 1 + 2 + 14 = 55`,
    and leaves zero live heap blocks. -/
theorem main_runs_clean :
    (runFn EmittedListFusionMod.module 128 EmittedListFusionMod.«main()» [] St.empty).map
        (fun (v, s) => (v, liveRcs s)) = .ok (.int 55, []) := by
  kernel_rfl

/-! ### 7. Universal ownership-ledger soundness for all 8 emitted functions -/

theorem sumFiltered_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedListFusionMod.module fuel EmittedListFusionMod.«sumFiltered(ptr,i64)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedListFusionMod.module fuel EmittedListFusionMod.«sumFiltered(ptr,i64)»
    args start r v valid done

theorem sumMapped_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedListFusionMod.module fuel EmittedListFusionMod.«sumMapped(ptr)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedListFusionMod.module fuel EmittedListFusionMod.«sumMapped(ptr)»
    args start r v valid done

theorem sumChain_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedListFusionMod.module fuel EmittedListFusionMod.«sumChain(ptr,i64)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedListFusionMod.module fuel EmittedListFusionMod.«sumChain(ptr,i64)»
    args start r v valid done

theorem countFiltered_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedListFusionMod.module fuel EmittedListFusionMod.«countFiltered(ptr,i64)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedListFusionMod.module fuel EmittedListFusionMod.«countFiltered(ptr,i64)»
    args start r v valid done

theorem tallyMapped_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedListFusionMod.module fuel EmittedListFusionMod.«tallyMapped(ptr)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedListFusionMod.module fuel EmittedListFusionMod.«tallyMapped(ptr)»
    args start r v valid done

theorem tallyMappedFold_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedListFusionMod.module fuel EmittedListFusionMod.«tallyMapped$fold0(ptr,i64,i64,ptr)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedListFusionMod.module fuel EmittedListFusionMod.«tallyMapped$fold0(ptr,i64,i64,ptr)»
    args start r v valid done

theorem tallyMappedSplit_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedListFusionMod.module fuel EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedListFusionMod.module fuel EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
    args start r v valid done

theorem main_ledger (r : St) (v : Val)
    (done : runFn EmittedListFusionMod.module 128 EmittedListFusionMod.«main()» [] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedListFusionMod.module 128 EmittedListFusionMod.«main()»
    [] St.empty r v St.empty_good done

end EmittedListFusion
