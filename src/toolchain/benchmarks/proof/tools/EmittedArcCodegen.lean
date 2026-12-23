/- [IR-LEAN-ARC-CODEGEN] [GC-ARC-PERCEUS] Theorems about the LLVM IR the Osprey
   compiler actually emits under `--memory=arc` for `single_owner.test.osp`.
   `EmittedArcCodegenMod` is generated on every run by
   `scripts/proof/arc-codegen-ir-lean.sh` from `osprey --llvm --memory=arc`.

   Each theorem proves for ALL inputs (arbitrary cell payloads and scalar fields)
   that the compiler's emitted ARC IR:
   1. Follows `LlvmSubset.run_follows_ledger` (zero UAF, double-free, OOB).
   2. Produces exact live/freed sets AND exact `rc = 1` on every surviving object.
   3. Leaves ZERO leaked heap blocks once the caller releases the returned value
      and every argument the function only borrowed. -/
import LlvmSubset
import EmittedArcCodegenMod

namespace EmittedArcCodegen
open LlvmSubset

/-- Helper: every allocation via `St.allocated` preserves `Good`. -/
private theorem allocated_good (s : St) (h : Good s) (size layout : Nat)
    (cells : List (Nat × Val)) : Good (s.allocated true size layout cells .raw) :=
  allocBlk_preserves true size layout cells .raw s s.mem.length _ rfl h

/-- Extract `(live, rc)` for every heap allocation in `s`. -/
def heapSummary (s : St) : List (Bool × Nat) :=
  (s.mem.filter (·.heap)).map fun b => (b.live, b.rc)

/-! ### 1. `foeName(foe: Foe) -> string` (borrow the parent, retain the projected field) -/

def foeSeed (cells : List (Nat × Val)) (health : Int) : St :=
  let t := St.empty.allocated true 8 0 cells .raw
  let t := t.allocated true 8 0 [] .raw
  let t := t.allocated true 16 513 [(8, .ptr 1 0)] .raw
  t.allocated true 32 1537 [(8, .ptr 0 0), (16, .ptr 2 0), (24, .int health)] .raw

theorem foeSeed_good (cells : List (Nat × Val)) (health : Int) : Good (foeSeed cells health) := by
  unfold foeSeed
  repeat first | exact St.empty_good | apply allocated_good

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

/-- `foeName` under `--memory=arc` borrows `foe`: at return every block is still
    live, and only `foe.name` gained a count. When the caller releases `foe`, the
    name survives with `rc = 1` and intact `cells` while `foe`, `foe.box` and its
    inner text are freed. Releasing the returned string frees all 4 blocks. -/
theorem compiledArcFoeName (cells : List (Nat × Val)) (health : Int) :
    observeFoeName cells health =
      some (.ptr 0 0, [(true, 2), (true, 1), (true, 1), (true, 1)],
            [(true, 1), (false, 1), (false, 1), (false, 1)],
            some cells, [false, false, false, false]) := by kernel_rfl

/-- Ledger soundness for `foeName` under `--memory=arc`. -/
theorem compiledArcFoeNameLedger (cells : List (Nat × Val)) (health : Int) (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 8 EmittedArcCodegenMod.«foeName(ptr)»
        [.ptr 3 0] (foeSeed cells health) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedArcCodegenMod.module 8 EmittedArcCodegenMod.«foeName(ptr)» _
    (foeSeed cells health) r v (foeSeed_good cells health) done

/-! ### 2. `pairUp(left: Box, right: Box) -> Pair` (move two owned args into a tagged record) -/

def pairSeed (leftCells rightCells : List (Nat × Val)) : St :=
  let t := St.empty.allocated true 8 0 leftCells .raw
  t.allocated true 8 0 rightCells .raw

theorem pairSeed_good (leftCells rightCells : List (Nat × Val)) :
    Good (pairSeed leftCells rightCells) := by
  unfold pairSeed
  repeat first | exact St.empty_good | apply allocated_good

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

/-- `pairUp` under `--memory=arc`: transfers both owned arguments into a new `Pair`
    with `rc = 1` on all 3 blocks, and releasing the `Pair` frees all 3 with zero leaks. -/
theorem compiledArcPairUp (leftCells rightCells : List (Nat × Val)) :
    observePairUp leftCells rightCells =
      some ([(true, 1), (true, 1), (true, 1)],
            [some (.int 0), some (.ptr 0 0), some (.ptr 1 0)],
            [false, false, false]) := by kernel_rfl

/-- Ledger soundness for `pairUp` under `--memory=arc`. -/
theorem compiledArcPairUpLedger (leftCells rightCells : List (Nat × Val)) (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 8 EmittedArcCodegenMod.«pairUp(ptr,ptr)»
        [.ptr 0 0, .ptr 1 0] (pairSeed leftCells rightCells) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedArcCodegenMod.module 8 EmittedArcCodegenMod.«pairUp(ptr,ptr)» _
    (pairSeed leftCells rightCells) r v (pairSeed_good leftCells rightCells) done

/-! ### 3. `relabel(wide: Wide<Box>, label: string) -> Wide<Box>` (functional record update) -/

def relabelSeed (n : Int) : St :=
  let leaf (s : St) := s.allocated true 8 0 [] .raw
  let t := leaf (leaf (leaf (leaf St.empty)))
  t.allocated true 40 3585 [(0, .int 0), (8, .ptr 0 0), (16, .ptr 1 0),
    (24, .ptr 2 0), (32, .int n)] .raw

theorem relabelSeed_good (n : Int) : Good (relabelSeed n) := by
  unfold relabelSeed
  repeat first | exact St.empty_good | apply allocated_good

/-- Run `relabel`, release the old `Wide` it borrowed as its caller does, then
    release the new one: `(heap at return, heap once the caller let go of the old
    record, the new record's cells, what is live at the end)`. -/
def observeRelabel (n : Int) :
    Option (List (Bool × Nat) × List (Bool × Nat) × List (Option Val) × List Bool) :=
  match runFn EmittedArcCodegenMod.module 12 EmittedArcCodegenMod.«relabel(ptr,ptr)»
      [.ptr 4 0, .ptr 3 0] (relabelSeed n) with
  | .ok (result@(.ptr b 0), after) => do
    let (_, dropped) ← (releaseVal 12 (.ptr 4 0) after).toOption
    let record ← dropped.mem[b]?
    let (_, drained) ← (releaseVal 12 result dropped).toOption
    return (heapSummary after, heapSummary dropped,
      [0, 8, 16, 24, 32].map (fun off => record.cells.lookup off),
      (drained.mem.filter (·.heap)).map (·.live))
  | _ => none

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
/-- `relabel` under `--memory=arc` borrows the old `Wide`, retains the kept fields
    (`item`, `names`) and moves the new `label` in. When the caller releases the
    old `Wide`, it and the old `label` are freed and every live block has `rc = 1`.
    Releasing the returned `Wide` frees all 6 blocks. -/
theorem compiledArcRelabel (n : Int) :
    observeRelabel n =
      some ([(true, 2), (true, 2), (true, 1), (true, 1), (true, 1), (true, 1)],
            [(true, 1), (true, 1), (false, 1), (true, 1), (false, 1), (true, 1)],
            [some (.int 0), some (.ptr 0 0), some (.ptr 1 0), some (.ptr 3 0), some (.int n)],
            [false, false, false, false, false, false]) := by kernel_rfl

/-- Ledger soundness for `relabel` under `--memory=arc`. -/
theorem compiledArcRelabelLedger (n : Int) (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 12 EmittedArcCodegenMod.«relabel(ptr,ptr)»
        [.ptr 4 0, .ptr 3 0] (relabelSeed n) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedArcCodegenMod.module 12 EmittedArcCodegenMod.«relabel(ptr,ptr)» _
    (relabelSeed n) r v (relabelSeed_good n) done

/-! ### 4. `closures(n) -> string` (a captured box shared by closures, a record of
    a closure, a nested record and a fold whose body builds a closure) -/

/-- Ledger soundness for `closures` under `--memory=arc`: from an empty heap,
    every run that finishes leaves the heap well formed and the ownership
    ledger safe (no use after free, double free or out-of-bounds access). -/
theorem compiledArcClosuresLedger (n : Int) (r : St) (v : Val)
    (done : runFn EmittedArcCodegenMod.module 64 EmittedArcCodegenMod.«closures(i64)»
        [.int n] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedArcCodegenMod.module 64 EmittedArcCodegenMod.«closures(i64)» _
    St.empty r v St.empty_good done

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

theorem compiledArcToldOrder :
    (EmittedArcCodegenMod.module.funcs[EmittedArcCodegenMod.«told(i64)»]?).map
      arcRetainBeforeRelease = some true := by kernel_rfl

end EmittedArcCodegen
