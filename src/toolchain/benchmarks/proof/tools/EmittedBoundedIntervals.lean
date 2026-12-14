/- [VERIFY-KERNEL-ONLY] [IR-LEAN] [GC-ARC-PERCEUS] [FAILURE-EXPLICIT]
   Emitted `--memory=arc` LLVM IR proofs for the shipped `@osprey/bounded`
   interval arithmetic module (`src/osprey/examples/disciplines/bounded/src/bounds.ospml`)
   via `src/osprey/examples/proof/safety/bounded_intervals`:
   - `Bounds::literal`, `Bounds::lowest`, `Bounds::highest`, `Bounds::head`
   - `probeCovers` (`Bounds::covers`)
   - `probeAdd` (`Bounds::add` + `checkedAdd` overflow rejection)
   - `probeSub` (`Bounds::subtract` + `checkedSub` overflow rejection)
   - `probeMul` (`Bounds::multiply` 4-corner hull + `numbers`/`absorb`/`lowest`/`highest`/`head`)

   `EmittedBoundedIntervalsMod` is generated on every run from the real compiled
   `bounds.ospml` by `scripts/proof/bounded-intervals-ir-lean.sh`. Mutating the
   shipped `bounds.ospml` (e.g. changing `checkedSub (a.lo, b.hi)` to
   `checkedSub (a.lo, b.lo)`) immediately breaks these theorems. -/
import LlvmSubset
import EmittedBoundedIntervalsMod

namespace EmittedBoundedIntervals
open LlvmSubset

/-- Exact singleton address of `Words::Unknown` (`@Unknown.sgl + 16`). -/
def unknownSingletonAddr : Int :=
  EmittedBoundedIntervalsMod.«global:__osp_7x626f756e646564_5x576f726473_7x556e6b6e6f776e.sgl» + 16

/-- Observed outcome of an emitted `Words::Interval` call (`Known Bound | Unknown`). -/
inductive IntervalSeen where
  | known (lo hi : Int) (liveHeap : Nat)
  | unknown (liveHeap : Nat)
  | other
  deriving DecidableEq, Repr

/-- Observed outcome of an emitted `probeCovers` (`i1`) call. -/
structure BoolSeen where
  result : Val
  liveHeap : Nat
  deriving DecidableEq, Repr

/-- Observed outcome of an emitted `Bounds::literal` call. -/
structure BoundSeen where
  lo : Option Val
  hi : Option Val
  liveHeap : Nat
  deriving DecidableEq, Repr

/-- Observed outcome of an emitted `List<int> -> int` helper (`lowest`, `highest`, `head`). -/
structure IntSeen where
  value : Val
  liveHeap : Nat
  deriving DecidableEq, Repr

def liveHeapCount (s : St) : Nat :=
  (s.mem.filter (fun b => b.heap && b.live)).length

def inspectInterval (r : Except Fault (Val × St)) : Option IntervalSeen :=
  match r with
  | .error _ => none
  | .ok (v, s) =>
      let live := liveHeapCount s
      match v with
      | .int addr =>
          if addr == unknownSingletonAddr then some (.unknown live)
          else some .other
      | .ptr b 0 =>
          match getBlk s.mem b with
          | some blk =>
              match blk.cells.lookup 0, blk.cells.lookup 8 with
              | some (.int 0), some (.ptr inner 0) =>
                  match getBlk s.mem inner with
                  | some ib =>
                      match ib.cells.lookup 8, ib.cells.lookup 16 with
                      | some (.int lo), some (.int hi) => some (.known lo hi live)
                      | _, _ => some .other
                  | none => some .other
              | _, _ => some .other
          | none => some .other
      | _ => some .other

def inspectBool (r : Except Fault (Val × St)) : Option BoolSeen :=
  match r with
  | .error _ => none
  | .ok (v, s) => some ⟨v, liveHeapCount s⟩

def inspectBound (r : Except Fault (Val × St)) : Option BoundSeen :=
  match r with
  | .error _ => none
  | .ok (.ptr b 0, s) =>
      match getBlk s.mem b with
      | some blk => some ⟨blk.cells.lookup 8, blk.cells.lookup 16, liveHeapCount s⟩
      | none => none
  | .ok _ => none

def inspectInt (r : Except Fault (Val × St)) : Option IntSeen :=
  match r with
  | .error _ => none
  | .ok (v, s) => some ⟨v, liveHeapCount s⟩

/-- Initial heap carrying a single live `List<int>` at block 0 for `lowest`/`highest`/`head`. -/
def listSt (xs : List Val) : St :=
  St.empty.allocated true 0 0 [] (.list xs false false)

theorem listSt_good (xs : List Val) : Good (listSt xs) :=
  allocBlk_preserves true 0 0 [] (.list xs false false) St.empty 0 _ rfl St.empty_good

/-! ### Functional & overflow-rejection theorems on emitted `bounds.ospml` IR (`axioms: none`) -/

/-- Emitted `Bounds::covers([0, 10], [2, 5]) = true` with zero leaked ARC heap blocks. -/
theorem covers_emitted_inside :
    inspectBool (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_11x70726f6265436f76657273(i64,i64,i64,i64)»
      [.int 0, .int 10, .int 2, .int 5] St.empty) =
    some ⟨.int 1, 0⟩ := by
  kernel_rfl

/-- Emitted `Bounds::covers([0, 10], [-1, 5]) = false` with zero leaked ARC heap blocks. -/
theorem covers_emitted_below_lo :
    inspectBool (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_11x70726f6265436f76657273(i64,i64,i64,i64)»
      [.int 0, .int 10, .int (-1), .int 5] St.empty) =
    some ⟨.int 0, 0⟩ := by
  kernel_rfl

/-- Emitted `Bounds::covers([0, 10], [2, 11]) = false` with zero leaked ARC heap blocks. -/
theorem covers_emitted_above_hi :
    inspectBool (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_11x70726f6265436f76657273(i64,i64,i64,i64)»
      [.int 0, .int 10, .int 2, .int 11] St.empty) =
    some ⟨.int 0, 0⟩ := by
  kernel_rfl

/-- Emitted `Bounds::add([1, 2], [3, 4]) = Known [4, 6]` with only the 2 returned ARC blocks live. -/
theorem add_emitted_known :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f6265416464(i64,i64,i64,i64)»
      [.int 1, .int 2, .int 3, .int 4] St.empty) =
    some (.known 4 6 2) := by
  kernel_rfl

/-- Emitted `Bounds::add([INT64_MAX, INT64_MAX], [1, 1]) = Unknown` with zero leaked ARC blocks. -/
theorem add_emitted_overflow_unknown :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f6265416464(i64,i64,i64,i64)»
      [.int 9223372036854775807, .int 9223372036854775807, .int 1, .int 1] St.empty) =
    some (.unknown 0) := by
  kernel_rfl

/-- Emitted `Bounds::subtract([10, 20], [1, 5]) = Known [5, 19]` (exact cross-endpoint subtraction). -/
theorem sub_emitted_known :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f6265537562(i64,i64,i64,i64)»
      [.int 10, .int 20, .int 1, .int 5] St.empty) =
    some (.known 5 19 2) := by
  kernel_rfl

/-- Emitted `Bounds::subtract([INT64_MIN, 0], [1, 1]) = Unknown` with zero leaked ARC blocks. -/
theorem sub_emitted_overflow_unknown :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f6265537562(i64,i64,i64,i64)»
      [.int (-9223372036854775808), .int 0, .int 1, .int 1] St.empty) =
    some (.unknown 0) := by
  kernel_rfl

/-- Emitted `Bounds::multiply([-2, 3], [-4, 5]) = Known [-12, 15]` via real emitted
    `checkedMul`, `numbers`, `absorb`, `lowest`, `highest`, and `head` with all
    intermediate ARC list/Result blocks freed. -/
theorem mul_emitted_four_corners :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 2000
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f62654d756c(i64,i64,i64,i64)»
      [.int (-2), .int 3, .int (-4), .int 5] St.empty) =
    some (.known (-12) 15 2) := by
  kernel_rfl

/-- Emitted `Bounds::multiply([-5, 2], [-1, 4]) = Known [-20, 8]`, where the
    `a.lo * b.hi = -20` corner uniquely attains the hull minimum. -/
theorem mul_emitted_neg_lo_hi :
    inspectInterval (runFn EmittedBoundedIntervalsMod.module 2000
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f62654d756c(i64,i64,i64,i64)»
      [.int (-5), .int 2, .int (-1), .int 4] St.empty) =
    some (.known (-20) 8 2) := by
  kernel_rfl

/-- Emitted `Bounds::literal(7) = Bound(lo = 7, hi = 7)` with 1 live block. -/
theorem literal_emitted_singleton :
    inspectBound (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_6x426f756e6473_7x6c69746572616c(i64)»
      [.int 7] St.empty) =
    some ⟨some (.int 7), some (.int 7), 1⟩ := by
  kernel_rfl

/-- Emitted `Bounds::lowest`, `Bounds::highest`, and `Bounds::head` over `[8, -12, 15, -10]`. -/
theorem list_helpers_emitted :
    inspectInt (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_6x426f756e6473_6x6c6f77657374(ptr)»
      [.ptr 0 0] (listSt [.int 8, .int (-12), .int 15, .int (-10)])) = some ⟨.int (-12), 1⟩ ∧
    inspectInt (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_6x426f756e6473_7x68696768657374(ptr)»
      [.ptr 0 0] (listSt [.int 8, .int (-12), .int 15, .int (-10)])) = some ⟨.int 15, 1⟩ ∧
    inspectInt (runFn EmittedBoundedIntervalsMod.module 400
      EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_6x426f756e6473_4x68656164(ptr)»
      [.ptr 0 0] (listSt [.int 8, .int (-12), .int 15, .int (-10)])) = some ⟨.int 8, 1⟩ := by
  refine ⟨?_, ?_, ?_⟩ <;> kernel_rfl

/-! ### Universal ARC ownership-ledger theorems across all 8 emitted functions -/

theorem probeCovers_ledger (a b c d : Int) (fuel : Nat) (r : St) (v : Val)
    (done : runFn EmittedBoundedIntervalsMod.module fuel
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_11x70726f6265436f76657273(i64,i64,i64,i64)»
      [.int a, .int b, .int c, .int d] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger _ fuel _ [.int a, .int b, .int c, .int d] St.empty r v St.empty_good done

theorem probeAdd_ledger (a b c d : Int) (fuel : Nat) (r : St) (v : Val)
    (done : runFn EmittedBoundedIntervalsMod.module fuel
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f6265416464(i64,i64,i64,i64)»
      [.int a, .int b, .int c, .int d] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger _ fuel _ [.int a, .int b, .int c, .int d] St.empty r v St.empty_good done

theorem probeSub_ledger (a b c d : Int) (fuel : Nat) (r : St) (v : Val)
    (done : runFn EmittedBoundedIntervalsMod.module fuel
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f6265537562(i64,i64,i64,i64)»
      [.int a, .int b, .int c, .int d] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger _ fuel _ [.int a, .int b, .int c, .int d] St.empty r v St.empty_good done

theorem probeMul_ledger (a b c d : Int) (fuel : Nat) (r : St) (v : Val)
    (done : runFn EmittedBoundedIntervalsMod.module fuel
      EmittedBoundedIntervalsMod.«__osp_13x626f756e6465645f70726f6f66_8x70726f62654d756c(i64,i64,i64,i64)»
      [.int a, .int b, .int c, .int d] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger _ fuel _ [.int a, .int b, .int c, .int d] St.empty r v St.empty_good done

theorem literal_ledger (n : Int) (fuel : Nat) (r : St) (v : Val)
    (done : runFn EmittedBoundedIntervalsMod.module fuel
      EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_6x426f756e6473_7x6c69746572616c(i64)»
      [.int n] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger _ fuel _ [.int n] St.empty r v St.empty_good done

theorem list_helpers_ledger (xs : List Val) (fuel : Nat) (r : St) (v : Val) :
    (runFn EmittedBoundedIntervalsMod.module fuel
      EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_6x426f756e6473_6x6c6f77657374(ptr)»
      [.ptr 0 0] (listSt xs) = .ok (v, r) → Good r ∧ OwnershipLedger.Safe (view r.mem)) ∧
    (runFn EmittedBoundedIntervalsMod.module fuel
      EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_6x426f756e6473_7x68696768657374(ptr)»
      [.ptr 0 0] (listSt xs) = .ok (v, r) → Good r ∧ OwnershipLedger.Safe (view r.mem)) ∧
    (runFn EmittedBoundedIntervalsMod.module fuel
      EmittedBoundedIntervalsMod.«__osp_7x626f756e646564_6x426f756e6473_4x68656164(ptr)»
      [.ptr 0 0] (listSt xs) = .ok (v, r) → Good r ∧ OwnershipLedger.Safe (view r.mem)) :=
  ⟨fun h => run_follows_ledger _ fuel _ [.ptr 0 0] (listSt xs) r v (listSt_good xs) h,
   fun h => run_follows_ledger _ fuel _ [.ptr 0 0] (listSt xs) r v (listSt_good xs) h,
   fun h => run_follows_ledger _ fuel _ [.ptr 0 0] (listSt xs) r v (listSt_good xs) h⟩

end EmittedBoundedIntervals
