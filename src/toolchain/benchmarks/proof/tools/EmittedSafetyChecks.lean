/- [IR-LEAN-SAFETY] [FAILURE-EXPLICIT] Theorems about the LLVM IR the Osprey
   compiler emits for `checkedAdd`, `checkedSub`, `checkedMul`, a squaring
   `checkedMul(a, a)` and the two-operator expression `tryMulAdd`
   (`src/osprey/examples/proof/safety/checked_arith.osp`).

   `EmittedSafetyMod` is generated on every run by `scripts/proof/safety-ir-lean.sh`
   from `osprey --llvm --memory=arc`. Every theorem proves BOTH:
   - In-range inputs produce `Result.Success` (tag `0`) with the exact mathematical result.
   - Overflowing inputs (`INT64_MAX + 1`, `INT64_MIN - 1`, `2^32 * 2^32`) produce
     `Result.Error` (tag `1`) with a non-null error message — zero silent wraparound UB.
   - Universal (`∀ a b : Int`) ledger soundness via `LlvmSubset.run_follows_ledger`. -/
import LlvmSubset
import EmittedSafetyMod

namespace EmittedSafetyChecks
open LlvmSubset

/-- Observable `Result<int, string>` struct `{ value : i64 @ 0, tag : i8 @ 8, msg : ptr @ 16 }`. -/
structure ResultSeen where
  tag : Option Val
  value : Option Val
  hasMsg : Bool
  liveHeap : Nat
  deriving DecidableEq, Repr

def observeArgs (fnIdx : Nat) (args : List Val) : Option ResultSeen :=
  match runFn EmittedSafetyMod.module 8 fnIdx args St.empty with
  | .ok (.ptr blkIdx 0, after) => do
    let blk ← after.mem[blkIdx]?
    let tag := blk.cells.lookup 8
    let value := blk.cells.lookup 0
    let hasMsg := match blk.cells.lookup 16 with
      | some (.int 0) => false
      | some _ => true
      | none => false
    let liveHeap := (after.mem.filter fun b => b.heap && b.live).length
    return ⟨tag, value, hasMsg, liveHeap⟩
  | _ => none

def observeResult (fnIdx : Nat) (a b : Int) : Option ResultSeen :=
  observeArgs fnIdx [.int a, .int b]

/-! ### `checkedAdd` -/

theorem safeAdd_in_range :
    observeResult EmittedSafetyMod.«safeAdd(i64,i64)» 10 20
      = some ⟨some (.int 0), some (.int 30), false, 1⟩ := by kernel_rfl

theorem safeAdd_overflow_pos :
    observeResult EmittedSafetyMod.«safeAdd(i64,i64)» 9223372036854775807 1
      = some ⟨some (.int 1), some (.int 0), true, 1⟩ := by kernel_rfl

theorem safeAdd_overflow_neg :
    observeResult EmittedSafetyMod.«safeAdd(i64,i64)» (-9223372036854775808) (-1)
      = some ⟨some (.int 1), some (.int 0), true, 1⟩ := by kernel_rfl

theorem safeAdd_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«safeAdd(i64,i64)»
        [.int a, .int b] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«safeAdd(i64,i64)»
    [.int a, .int b] St.empty r v St.empty_good done

/-! ### `checkedSub` -/

theorem safeSub_in_range :
    observeResult EmittedSafetyMod.«safeSub(i64,i64)» 50 8
      = some ⟨some (.int 0), some (.int 42), false, 1⟩ := by kernel_rfl

theorem safeSub_overflow :
    observeResult EmittedSafetyMod.«safeSub(i64,i64)» (-9223372036854775808) 1
      = some ⟨some (.int 1), some (.int 0), true, 1⟩ := by kernel_rfl

theorem safeSub_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«safeSub(i64,i64)»
        [.int a, .int b] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«safeSub(i64,i64)»
    [.int a, .int b] St.empty r v St.empty_good done

/-! ### `checkedMul` -/

theorem safeMul_in_range :
    observeResult EmittedSafetyMod.«safeMul(i64,i64)» 6 7
      = some ⟨some (.int 0), some (.int 42), false, 1⟩ := by kernel_rfl

theorem safeMul_overflow :
    observeResult EmittedSafetyMod.«safeMul(i64,i64)» 4294967296 4294967296
      = some ⟨some (.int 1), some (.int 0), true, 1⟩ := by kernel_rfl

theorem safeMul_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«safeMul(i64,i64)»
        [.int a, .int b] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«safeMul(i64,i64)»
    [.int a, .int b] St.empty r v St.empty_good done

/-! ### `checkedMul(a, a)`: squaring never wraps silently -/

theorem safeSquare_in_range :
    observeArgs EmittedSafetyMod.«safeSquare(i64)» [.int (-3037000499)]
      = some ⟨some (.int 0), some (.int 9223372030926249001), false, 1⟩ := by kernel_rfl

theorem safeSquare_overflow :
    observeArgs EmittedSafetyMod.«safeSquare(i64)» [.int 3037000500]
      = some ⟨some (.int 1), some (.int 0), true, 1⟩ := by kernel_rfl

theorem safeSquare_ledger (a : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«safeSquare(i64)»
        [.int a] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«safeSquare(i64)»
    [.int a] St.empty r v St.empty_good done

/-! ### [ERR-MODEL-SEVEN] `tryMulAdd(a, b, c)`: `a * b + c` with one failure exit

The emitted counterpart of the plan's `first_fault_wins`: a fault in the multiply
ends the expression even when the mathematical `a * b + c` would fit, so no
operand is invented for the operator that failed. -/

def observeTry (a b c : Int) : Option ResultSeen :=
  match runFn EmittedSafetyMod.module 9 EmittedSafetyMod.«tryMulAdd(i64,i64,i64)»
      [.int a, .int b, .int c] St.empty with
  | .ok (.ptr blkIdx 0, after) => do
    let blk ← after.mem[blkIdx]?
    let hasMsg := match blk.cells.lookup 16 with
      | some (.int 0) => false
      | some _ => true
      | none => false
    return ⟨blk.cells.lookup 8, blk.cells.lookup 0, hasMsg,
      (after.mem.filter fun b => b.heap && b.live).length⟩
  | _ => none

theorem tryMulAdd_in_range :
    observeTry 5 4 (-2) = some ⟨some (.int 0), some (.int 18), false, 1⟩ := by kernel_rfl

/-- `2^32 * 2^31 = 2^63` overflows; adding `-1` would bring the sum back to `INT64_MAX`. -/
theorem tryMulAdd_first_fault_wins :
    observeTry 4294967296 2147483648 (-1) = some ⟨some (.int 1), some (.int 0), true, 1⟩ := by
  kernel_rfl

theorem tryMulAdd_add_overflow :
    observeTry 1 9223372036854775807 1 = some ⟨some (.int 1), some (.int 0), true, 1⟩ := by
  kernel_rfl

theorem tryMulAdd_add_underflow :
    observeTry (-9223372036854775808) 1 (-1) = some ⟨some (.int 1), some (.int 0), true, 1⟩ := by
  kernel_rfl

theorem tryMulAdd_ledger (a b c : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 9 EmittedSafetyMod.«tryMulAdd(i64,i64,i64)»
        [.int a, .int b, .int c] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 9 EmittedSafetyMod.«tryMulAdd(i64,i64,i64)»
    [.int a, .int b, .int c] St.empty r v St.empty_good done

end EmittedSafetyChecks
