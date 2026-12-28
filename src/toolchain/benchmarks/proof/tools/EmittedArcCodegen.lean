/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-ARC-CODEGEN] [GC-ARC-PERCEUS] Theorems about the LLVM IR the Osprey
   compiler actually emits under `--memory=arc` for `single_owner.test.osp`.
   `EmittedArcCodegenMod` is generated on every run by
   `scripts/proof/arc-codegen-ir-lean.sh` from `osprey --llvm --memory=arc`.

   Three of the five theorems (`compiledArcFoeName`, `compiledArcPairUp`,
   `compiledArcRelabel`) are for all cell payloads and scalar fields. The other two
   (`compiledArcFoeNameOrder`, `compiledArcToldOrder`) only look at the order of the
   instructions and run nothing. The three show that the compiler's emitted ARC IR:
   1. Produces exact live/freed sets AND exact `rc = 1` on every surviving object.
   2. Leaves ZERO leaked heap blocks once the caller releases the returned value
      and every argument the function only borrowed.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_alloc_tagged`, `osp_alloc_tagged_noinit`,
   `osp_release`, `osp_retain`, `osp_reuse`, `osp_string_compare`, `osp_string_concat`, `osp_string_concat_parts`, `osp_strlen`,
   `osprey_list_append_of`, `osprey_list_append_take`, `osprey_list_append_take_owned`,
   `osprey_list_append_take_owned_cursor`, `osprey_list_builder_new_of`, `osprey_list_builder_push_borrowed`,
   `osprey_list_builder_seal`, `osprey_list_empty`, `osprey_list_get`, `osprey_list_length`, `sprintf_i64`) does
   what `LlvmSubset` says it does (`LlvmSubset/Runtime.lean` and the files beside it). `_test_gate_runtime-table`
   tests that description against the C runtime on scripted calls, and is not known to cover every call listed here.
   No theorem ties the description to the runtime. THE DESCRIPTION IS KNOWN TO BE WRONG in places: it says an allocation always succeeds, and the real `osp_alloc` returns NULL when memory runs out or the size is over 4294967295, after which this IR writes through address 0. So nothing here holds for a run in which an allocation fails.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedArcCodegenMod

namespace EmittedArcCodegen
open LlvmSubset

/-- Extract `(live, rc)` for every heap allocation in `s`. -/
def heapSummary (s : St) : List (Bool × Nat) :=
  (s.mem.filter (·.heap)).map fun b => (b.live, b.rc)

/-! ### 1. `foeName(foe: Foe) -> string` (borrow the parent, retain the projected field) -/

def foeSeed (cells : List (Nat × Val)) (health : Int) : St :=
  let t := St.empty.allocated true 8 0 cells .raw
  let t := t.allocated true 8 0 [] .raw
  let t := t.allocated true 16 513 [(8, .ptr 1 0)] .raw
  t.allocated true 32 1537 [(8, .ptr 0 0), (16, .ptr 2 0), (24, .int health)] .raw

/-- Run `foeName`, release the record it borrowed as its caller does, then
    release the returned string: `(result, heap at return, heap once the caller
    let go of `foe`, the name's cells there, what is live at the end)`. -/
def observeFoeName (cells : List (Nat × Val)) (health : Int) :
    Option (Val × List (Bool × Nat) × List (Bool × Nat) × Option (List (Nat × Val)) × List Bool) :=
  match runFn EmittedArcCodegenMod.module 8 EmittedArcCodegenMod.«foeName(ptr)»
      [.ptr 3 0] (foeSeed cells health) with
  | .ok (result, after) => do
    let (_, dropped) ← (releaseVal 12 (.ptr 3 0) after).toOption
    let (_, drained) ← (releaseVal 12 result dropped).toOption
    return (result, heapSummary after, heapSummary dropped, (dropped.mem[0]?).map (·.cells),
      (drained.mem.filter (·.heap)).map (·.live))
  | _ => none

-- WEAK: it only repeats the code.
/-- `foeName` under `--memory=arc` borrows `foe`: at return every block is still
    live, and only `foe.name` gained a count. When the caller releases `foe`, the
    name survives with `rc = 1` and intact `cells` while `foe`, `foe.box` and its
    inner text are freed. Releasing the returned string frees all 4 blocks. -/
theorem compiledArcFoeName (cells : List (Nat × Val)) (health : Int) :
    observeFoeName cells health =
      some (.ptr 0 0, [(true, 2), (true, 1), (true, 1), (true, 1)],
            [(true, 1), (false, 1), (false, 1), (false, 1)],
            some cells, [false, false, false, false]) := by kernel_rfl

/-! ### 2. `pairUp(left: Box, right: Box) -> Pair` (move two owned args into a tagged record) -/

def pairSeed (leftCells rightCells : List (Nat × Val)) : St :=
  let t := St.empty.allocated true 8 0 leftCells .raw
  t.allocated true 8 0 rightCells .raw

def observePairUp (leftCells rightCells : List (Nat × Val)) :
    Option (List (Bool × Nat) × List (Option Val) × List Bool) :=
  match runFn EmittedArcCodegenMod.module 8 EmittedArcCodegenMod.«pairUp(ptr,ptr)»
      [.ptr 0 0, .ptr 1 0] (pairSeed leftCells rightCells) with
  | .ok (result@(.ptr b 0), after) => do
    let pairBlk ← after.mem[b]?
    let (_, drained) ← (releaseVal 12 result after).toOption
    return (heapSummary after,
      [0, 8, 16].map (fun off => pairBlk.cells.lookup off),
      (drained.mem.filter (·.heap)).map (·.live))
  | _ => none

-- WEAK: it only repeats the code.
/-- `pairUp` under `--memory=arc`: transfers both owned arguments into a new `Pair`
    with `rc = 1` on all 3 blocks, and releasing the `Pair` frees all 3 with zero leaks. -/
theorem compiledArcPairUp (leftCells rightCells : List (Nat × Val)) :
    observePairUp leftCells rightCells =
      some ([(true, 1), (true, 1), (true, 1)],
            [some (.int 0), some (.ptr 0 0), some (.ptr 1 0)],
            [false, false, false]) := by kernel_rfl

/-! ### 3. `relabel(wide: Wide<Box>, label: string) -> Wide<Box>` (functional record update) -/

def relabelSeed (n : Int) : St :=
  let leaf (s : St) := s.allocated true 8 0 [] .raw
  let t := leaf (leaf (leaf (leaf St.empty)))
  t.allocated true 40 3585 [(0, .int 0), (8, .ptr 0 0), (16, .ptr 1 0),
    (24, .ptr 2 0), (32, .int n)] .raw

/-- The cells of a `Wide`: tag, `item`, `names`, `label`, `n`. -/
def wideCells (blk : Blk) : List (Option Val) :=
  [0, 8, 16, 24, 32].map (fun off => blk.cells.lookup off)

/-- Run `relabel` on a `Wide` that `owners` references hold, one of them the
    caller's, which `relabel` takes [MEM-REUSE-WHEN]. Then release the record it
    returned, and the reference a second owner still has: `(the record returned,
    the heap at return, the cells of the returned record, the cells of the block
    that came in, what is live at the end)`. -/
def observeRelabel (owners : Nat) (n : Int) :
    Option (Val × List (Bool × Nat) × List (Option Val) × List (Option Val) × List Bool) := do
  let (_, seed) ← (setRc 4 owners (relabelSeed n)).toOption
  match runFn EmittedArcCodegenMod.module 12 EmittedArcCodegenMod.«relabel(ptr,ptr)»
      [.ptr 4 0, .ptr 3 0] seed with
  | .ok (result@(.ptr b 0), after) => do
    let record ← after.mem[b]?
    let old ← after.mem[4]?
    let (_, drained) ← (releaseVal 12 result after).toOption
    let (_, ended) ← if Nat.beq owners 1 then some ((), drained)
      else (releaseVal 12 (.ptr 4 0) drained).toOption
    return (result, heapSummary after, wideCells record, wideCells old,
      (ended.mem.filter (·.heap)).map (·.live))
  | _ => none

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
-- WEAK: it only repeats the code.
/-- `relabel` under `--memory=arc`, for both answers of `osp_reuse`.

    Given the one reference to a `Wide` [MEM-REUSE-RECORD], it returns the block
    that came in, with the new `label` moved in and the old `label` freed. No
    block is made, every live block has `rc = 1`, and releasing the returned
    `Wide` frees all 5 blocks.

    Given a `Wide` that a second owner holds too [MEM-REUSE-SAFETY], it returns
    a new block. The block that came in keeps its old `label` and every other
    cell, with the one reference left; the kept fields (`item`, `names`) are
    held twice. Releasing both records frees all 6 blocks. -/
theorem compiledArcRelabel (n : Int) :
    (observeRelabel 1 n, observeRelabel 2 n) =
      (some (.ptr 4 0,
            [(true, 1), (true, 1), (false, 1), (true, 1), (true, 1)],
            [some (.int 0), some (.ptr 0 0), some (.ptr 1 0), some (.ptr 3 0), some (.int n)],
            [some (.int 0), some (.ptr 0 0), some (.ptr 1 0), some (.ptr 3 0), some (.int n)],
            [false, false, false, false, false]),
       some (.ptr 8 0,
            [(true, 2), (true, 2), (true, 1), (true, 1), (true, 1), (true, 1)],
            [some (.int 0), some (.ptr 0 0), some (.ptr 1 0), some (.ptr 3 0), some (.int n)],
            [some (.int 0), some (.ptr 0 0), some (.ptr 1 0), some (.ptr 2 0), some (.int n)],
            [false, false, false, false, false, false])) := by kernel_rfl

/-! ### 4. Order of retain and release -/

/-- Retain and release calls in program order. -/
private def ownershipCalls (block : Block) : List (Bool × Nat) :=
  block.body.filterMap fun
    | .call none (.ext .osp_retain) [arg] => some (true, arg)
    | .call none (.ext .osp_release) [arg] => some (false, arg)
    | _ => none

/-- The returned field of a borrowed parent is retained, and nothing is released. -/
def arcRetainsBorrowedField (f : Func) : Bool :=
  match f.blocks with
  | [entry] =>
    match ownershipCalls entry, entry.term with
    | [(true, field)], .ret (some returned) => field == returned
    | _, _ => false
  | _ => false

-- WEAK: it only repeats the code.
theorem compiledArcFoeNameOrder :
    (EmittedArcCodegenMod.module.funcs[EmittedArcCodegenMod.«foeName(ptr)»]?).map
      arcRetainsBorrowedField = some true := by kernel_rfl

/-- The returned field is retained before the owned parent is released, in the
    last three blocks; no earlier block touches a count. The exit guard releases
    exactly once on the non-null edge and skips only null. -/
def arcRetainBeforeRelease (f : Func) : Bool :=
  match f.blocks.reverse with
  | done :: drop :: join :: earlier =>
    match ownershipCalls join, ownershipCalls drop, ownershipCalls done,
          join.body.getLast?, join.term, drop.term, done.term with
    | [(true, field)], [(false, parent)], [],
      some (.icmp predicate .ne .ptr tested nullReg),
      .condBr condition onOwned [] onNull [], .br last [], .ret (some returned) =>
        predicate == condition && tested == parent && field == returned &&
          onOwned == earlier.length + 1 && onNull == earlier.length + 2 && last == onNull &&
          earlier.all (fun block => (ownershipCalls block).isEmpty) &&
          f.blocks.head?.any fun entry => entry.body.any fun
            | .const id 0 => id == nullReg
            | _ => false
    | _, _, _, _, _, _, _ => false
  | _ => false

-- WEAK: it only repeats the code.
theorem compiledArcToldOrder :
    (EmittedArcCodegenMod.module.funcs[EmittedArcCodegenMod.«told(i64)»]?).map
      arcRetainBeforeRelease = some true := by kernel_rfl

end EmittedArcCodegen
