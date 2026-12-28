/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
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
   3. Runs on SHORT LISTS ONLY: no theorem covers a list of more than two elements.
      `sumFiltered`, `sumChain` and `countFiltered` are covered for every threshold only on
      the empty list, and otherwise on chosen lists. `sumMapped` and the `Tally` split are
      covered for every 64-bit element of a list of one or two.
   4. `main()` exercises every fused function and returns 55 with zero live heap
      blocks.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_mem_boot`, `osp_prof_boot`, `osp_release`,
   `osp_retain`, `osprey_list_append_take`, `osprey_list_empty`, `osprey_list_length`, `osprey_list_read_chunk`)
   does what `LlvmSubset` says it does (`LlvmSubset/Runtime.lean` and the files beside it).
   `_test_gate_runtime-table` tests that description against the C runtime on scripted calls, and is not known to
   cover every call listed here. No theorem ties the description to the runtime. THE DESCRIPTION IS KNOWN TO BE WRONG in places: it says an allocation always succeeds, and the real `osp_alloc` returns NULL when memory runs out or the size is over 4294967295, after which this IR writes through address 0. So nothing here holds for a run in which an allocation fails.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedListFusionMod

namespace EmittedListFusion
open LlvmSubset

/-- Initial heap holding one scalar list `xs` at allocation 0 (`rc = 1`). -/
def oneList (xs : List Val) : St :=
  St.empty.allocated true 0 0 [] (.list xs false false)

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

/-- What `check` says of function `idx` of the module, by name: a number would move with every function added before it. -/
def ofFunction (idx : Nat) (check : Func → Bool) : Option Bool :=
  (EmittedListFusionMod.module.funcs[idx]?).map check

/-- None of the 4 scalar fused functions allocates heap memory or touches a list
    builder anywhere in its emitted LLVM IR. -/
theorem scalar_fusions_zero_alloc_and_builder :
    ofFunction EmittedListFusionMod.«sumFiltered» (funcFreeOf · allocAndBuilderExts) = some true ∧
    ofFunction EmittedListFusionMod.«sumMapped» (funcFreeOf · allocAndBuilderExts) = some true ∧
    ofFunction EmittedListFusionMod.«sumChain» (funcFreeOf · allocAndBuilderExts) = some true ∧
    ofFunction EmittedListFusionMod.«countFiltered» (funcFreeOf · allocAndBuilderExts) = some true := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-- `tallyMapped`, `tallyMapped$fold0`, and `tallyMapped$fold0$split` never
    build an intermediate list, and `tallyMapped$fold0$split` never allocates
    inside any loop block. -/
theorem tally_fusion_zero_builder_and_loop_alloc :
    ofFunction EmittedListFusionMod.«tallyMapped» (funcFreeOf · listBuilderExts) = some true ∧
    ofFunction EmittedListFusionMod.«tallyMapped$fold0» (funcFreeOf · listBuilderExts) = some true ∧
    ofFunction EmittedListFusionMod.«tallyMapped$fold0$split» (funcFreeOf · listBuilderExts) = some true ∧
    ofFunction EmittedListFusionMod.«tallyMapped$fold0$split» (loopsFreeOf · [.osp_alloc, .osp_alloc_tagged]) = some true := by
  refine ⟨?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-! ### 1. `sumFiltered` ([OPT-FOLD-FILTER-FUSION]) -/

-- WEAK: it only repeats the code.
/-- For EVERY 64-bit threshold `lo`: folding a filtered empty list returns 0 with 0 allocs. -/
theorem sumFiltered_empty (lo : Int) :
    observeInt EmittedListFusionMod.«sumFiltered(ptr,i64)» (oneList []) [.ptr 0 0, .int lo] =
      .ok (.int 0, 0, [1]) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Concrete keep/drop/boundary witnesses (`<= lo` dropped, `> lo` summed), 0 allocs. -/
theorem sumFiltered_cases :
    observeInt EmittedListFusionMod.«sumFiltered(ptr,i64)»
        (oneList [.int 2, .int 5, .int 3, .int 8]) [.ptr 0 0, .int 3] = .ok (.int 13, 0, [1]) ∧
    observeInt EmittedListFusionMod.«sumFiltered(ptr,i64)»
        (oneList [.int (-5), .int 0, .int 3]) [.ptr 0 0, .int 3] = .ok (.int 0, 0, [1]) := by
  refine ⟨?_, ?_⟩ <;> kernel_rfl

/-! ### 2. `sumMapped` ([OPT-FOLD-MAP-FUSION]) -/

-- WEAK: it only repeats the code.
theorem sumMapped_empty :
    observeInt EmittedListFusionMod.«sumMapped(ptr)» (oneList []) [.ptr 0 0] =
      .ok (.int 0, 0, [1]) := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
-- WEAK: it only checks picked inputs.
/-- For EVERY 64-bit `p`, `q`: `sumMapped([p, q])` computes
    `(3*p + 1) + (3*q + 1)` (mod 2^64) in one pass with 0 heap allocations. -/
theorem sumMapped_two (p q : Int) :
    observeInt EmittedListFusionMod.«sumMapped(ptr)» (oneList [.int p, .int q]) [.ptr 0 0] =
      .ok (.int (add64 (add64 0 (add64 (mul64 p 3) 1)) (add64 (mul64 q 3) 1)), 0, [1]) := by
  kernel_rfl

/-! ### 3. `sumChain` ([OPT-FOLD-MAP-FUSION] + [OPT-FOLD-FILTER-FUSION]) -/

-- WEAK: it only repeats the code.
/-- For EVERY 64-bit threshold `lo`: chained map+filter over empty list returns 0, 0 allocs. -/
theorem sumChain_empty (lo : Int) :
    observeInt EmittedListFusionMod.«sumChain(ptr,i64)» (oneList []) [.ptr 0 0, .int lo] =
      .ok (.int 0, 0, [1]) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Chained filter (`> 3`) then map (`* 2`) then sum over `[2, 5, 3, 6]` = `(5*2)+(6*2) = 22`, 0 allocs. -/
theorem sumChain_cases :
    observeInt EmittedListFusionMod.«sumChain(ptr,i64)»
        (oneList [.int 2, .int 5, .int 3, .int 6]) [.ptr 0 0, .int 3] = .ok (.int 22, 0, [1]) ∧
    observeInt EmittedListFusionMod.«sumChain(ptr,i64)»
        (oneList [.int 1, .int 3]) [.ptr 0 0, .int 3] = .ok (.int 0, 0, [1]) := by
  refine ⟨?_, ?_⟩ <;> kernel_rfl

/-! ### 4. `countFiltered` ([OPT-FILTER-LENGTH-FUSION]) -/

-- WEAK: it only repeats the code.
/-- For EVERY 64-bit threshold `lo`: counting a filtered empty list returns 0, 0 allocs. -/
theorem countFiltered_empty (lo : Int) :
    observeInt EmittedListFusionMod.«countFiltered(ptr,i64)» (oneList []) [.ptr 0 0, .int lo] =
      .ok (.int 0, 0, [1]) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Concrete keep/drop/boundary witnesses for `listLength(filterList(..))`, 0 allocs. -/
theorem countFiltered_cases :
    observeInt EmittedListFusionMod.«countFiltered(ptr,i64)»
        (oneList [.int 2, .int 5, .int 3, .int 8]) [.ptr 0 0, .int 3] = .ok (.int 2, 0, [1]) ∧
    observeInt EmittedListFusionMod.«countFiltered(ptr,i64)»
        (oneList [.int (-1), .int 3]) [.ptr 0 0, .int 3] = .ok (.int 0, 0, [1]) := by
  refine ⟨?_, ?_⟩ <;> kernel_rfl

/-! ### 5. `tallyMapped` ([OPT-FOLD-MAP-FUSION] + [OPT-LOOP-RECORD-SPLIT]) -/

-- WEAK: it only checks picked inputs.
/-- For EVERY starting `h`, `s`: empty run builds the unchanged `Tally` once on exit. -/
theorem tallyMappedSplit_empty (h s : Int) :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList []) [.ptr 0 0, .int 0, .int 0, .int h, .int s] =
      .ok ⟨some (.int h), some (.int s), 1, [1, 1]⟩ := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Concrete empty-run witness for fast cross-backend kernel replay (#805). -/
theorem tallyMappedSplit_empty_concrete :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList []) [.ptr 0 0, .int 0, .int 0, .int 4, .int 9] =
      .ok ⟨some (.int 4), some (.int 9), 1, [1, 1]⟩ := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- For EVERY 64-bit `p`: `tallyMapped$fold0$split([p])` computes
    `hits = 1, sum = 2*p` with exactly 1 allocation (the exit record). -/
theorem tallyMappedSplit_one (p : Int) :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList [.int p]) [.ptr 0 0, .int 0, .int 1, .int 0, .int 0] =
      .ok ⟨some (.int 1), some (.int (add64 0 (mul64 p 2))), 1, [1, 1]⟩ := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Concrete one-element witness for fast cross-backend kernel replay (#805). -/
theorem tallyMappedSplit_one_concrete :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList [.int 5]) [.ptr 0 0, .int 0, .int 1, .int 0, .int 0] =
      .ok ⟨some (.int 1), some (.int 10), 1, [1, 1]⟩ := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- Concrete two-element witness for `tallyMapped$fold0$split([3, 7])` = `Tally { 2, 20 }`, 1 alloc. -/
theorem tallyMappedSplit_two_concrete :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList [.int 3, .int 7]) [.ptr 0 0, .int 0, .int 2, .int 0, .int 0] =
      .ok ⟨some (.int 2), some (.int 20), 1, [1, 1]⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
-- WEAK: it only checks picked inputs.
/-- For EVERY 64-bit `p`, `q`: `tallyMapped$fold0$split([p, q])` computes
    `hits = 2, sum = (2*p) + (2*q)` with exactly 1 allocation (the exit record).
    Verified by Lean's kernel on every run and mutant check. -/
theorem tallyMappedSplit_two (p q : Int) :
    observeTally EmittedListFusionMod.«tallyMapped$fold0$split(ptr,i64,i64,i64,i64)»
        (oneList [.int p, .int q]) [.ptr 0 0, .int 0, .int 2, .int 0, .int 0] =
      .ok ⟨some (.int 2), some (.int (add64 (add64 0 (mul64 p 2)) (mul64 q 2))), 1, [1, 1]⟩ := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `tallyMapped$fold0` reads `hits` and `sum` out of the seed record and folds
    from them: `[3, 7]` from `Tally { 4, 9 }` is `Tally { 6, 29 }`. The seed is
    left for its owner to free. -/
theorem tallyMappedFold_from_seed :
    observeTally EmittedListFusionMod.«tallyMapped$fold0(ptr,i64,i64,ptr)»
        ((oneList [.int 3, .int 7]).allocated true 24 0
          [(0, .int 0), (8, .int 4), (16, .int 9)] .raw)
        [.ptr 0 0, .int 0, .int 2, .ptr 1 0] =
      .ok ⟨some (.int 6), some (.int 29), 1, [1, 1, 1]⟩ := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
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

end EmittedListFusion
