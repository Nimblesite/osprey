/- [IR-LEAN-SAFETY] [FAILURE-EXPLICIT] Theorems about the LLVM IR the Osprey
   compiler emits for `checkedAdd`, `checkedSub`, `checkedMul`, a squaring
   `checkedMul(a, a)` the two-operator expression `tryMulAdd` and the declared error set `price` / `quoteCode`
   (`src/osprey/examples/proof/safety/checked_arith.osp`).

   `EmittedSafetyMod` is generated on every run by `scripts/proof/safety-ir-lean.sh`
   from `osprey --llvm --memory=arc`. Every theorem proves BOTH:
   - In-range inputs produce `Result.Success` (tag `0`) with the exact mathematical result.
   - Overflowing inputs (`INT64_MAX + 1`, `INT64_MIN - 1`, `2^32 * 2^32`) produce
     typed `Result.Error` (tag `2`) whose boxed `ArithFault` holds the exact
     `@Overflow.sgl + 16` singleton address — zero silent wraparound UB.
   - Universal (`∀ a b : Int`) ledger soundness via `LlvmSubset.run_follows_ledger`. -/
import LlvmSubset
import EmittedSafetyMod

namespace EmittedSafetyChecks
open LlvmSubset

/-- Which exact `ArithKind` singleton address a live `Result.Error(ArithFault { kind })`
    holds (`@Overflow.sgl + 16`, `@DivideByZero.sgl + 16`, `@RemainderByZero.sgl + 16`),
    never an arbitrary non-zero word. -/
inductive FaultKindSeen where
  | none
  | overflow
  | divideByZero
  | remainderByZero
  deriving DecidableEq, Repr

/-- Observable `Result<int, ArithFault>` struct `{ value : i64 @ 0, tag : i8 @ 8, err : ptr @ 16 }`. -/
structure ResultSeen where
  tag : Option Val
  value : Option Val
  faultKind : FaultKindSeen
  liveHeap : Nat
  deriving DecidableEq, Repr

def overflowSingletonAddr : Nat := (EmittedSafetyMod.«global:Overflow.sgl» + 16).toNat
def divideByZeroSingletonAddr : Nat := (EmittedSafetyMod.«global:DivideByZero.sgl» + 16).toNat
def remainderByZeroSingletonAddr : Nat := (EmittedSafetyMod.«global:RemainderByZero.sgl» + 16).toNat

def arithFaultKind (mem : List Blk) (slot : Option Val) : FaultKindSeen :=
  match slot with
  | some (.ptr boxIdx 0) =>
    match mem[boxIdx]? with
    | some boxBlk =>
      match lookupReg 8 boxBlk.cells with
      | some (.ptr faultIdx 0) =>
        match mem[faultIdx]? with
        | some faultBlk =>
          match lookupReg 0 faultBlk.cells, lookupReg 8 faultBlk.cells with
          | some (.int 0), some (.int (.ofNat k)) =>
            if Nat.beq k overflowSingletonAddr then .overflow
            else if Nat.beq k divideByZeroSingletonAddr then .divideByZero
            else if Nat.beq k remainderByZeroSingletonAddr then .remainderByZero
            else .none
          | _, _ => .none
        | none => .none
      | _ => .none
    | none => .none
  | _ => .none

def observeResultAt (fuel fnIdx : Nat) (args : List Val) : Option ResultSeen :=
  match runFn EmittedSafetyMod.module fuel fnIdx args St.empty with
  | .ok (.ptr blkIdx 0, after) => do
    let blk ← after.mem[blkIdx]?
    let tag := lookupReg 8 blk.cells
    let value := lookupReg 0 blk.cells
    let faultKind := arithFaultKind after.mem (lookupReg 16 blk.cells)
    let liveHeap := (after.mem.filter fun b => b.heap && b.live).length
    return ⟨tag, value, faultKind, liveHeap⟩
  | _ => none

def observeArgs (fnIdx : Nat) (args : List Val) : Option ResultSeen :=
  observeResultAt 8 fnIdx args

def observeResult (fnIdx : Nat) (a b : Int) : Option ResultSeen :=
  observeArgs fnIdx [.int a, .int b]

/-! ### `checkedAdd` -/

theorem safeAdd_in_range :
    observeResult EmittedSafetyMod.«safeAdd(i64,i64)» 10 20
      = some ⟨some (.int 0), some (.int 30), .none, 1⟩ := by kernel_rfl

theorem safeAdd_overflow_pos :
    observeResult EmittedSafetyMod.«safeAdd(i64,i64)» 9223372036854775807 1
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

theorem safeAdd_overflow_neg :
    observeResult EmittedSafetyMod.«safeAdd(i64,i64)» (-9223372036854775808) (-1)
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

theorem safeAdd_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«safeAdd(i64,i64)»
        [.int a, .int b] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«safeAdd(i64,i64)»
    [.int a, .int b] St.empty r v St.empty_good done

/-! ### `checkedSub` -/

theorem safeSub_in_range :
    observeResult EmittedSafetyMod.«safeSub(i64,i64)» 50 8
      = some ⟨some (.int 0), some (.int 42), .none, 1⟩ := by kernel_rfl

theorem safeSub_overflow :
    observeResult EmittedSafetyMod.«safeSub(i64,i64)» (-9223372036854775808) 1
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

theorem safeSub_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«safeSub(i64,i64)»
        [.int a, .int b] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«safeSub(i64,i64)»
    [.int a, .int b] St.empty r v St.empty_good done

/-! ### `checkedMul` -/

theorem safeMul_in_range :
    observeResult EmittedSafetyMod.«safeMul(i64,i64)» 6 7
      = some ⟨some (.int 0), some (.int 42), .none, 1⟩ := by kernel_rfl

theorem safeMul_overflow :
    observeResult EmittedSafetyMod.«safeMul(i64,i64)» 4294967296 4294967296
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

theorem safeMul_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«safeMul(i64,i64)»
        [.int a, .int b] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«safeMul(i64,i64)»
    [.int a, .int b] St.empty r v St.empty_good done

/-! ### `checkedMul(a, a)`: squaring never wraps silently -/

theorem safeSquare_in_range :
    observeArgs EmittedSafetyMod.«safeSquare(i64)» [.int (-3037000499)]
      = some ⟨some (.int 0), some (.int 9223372030926249001), .none, 1⟩ := by kernel_rfl

theorem safeSquare_overflow :
    observeArgs EmittedSafetyMod.«safeSquare(i64)» [.int 3037000500]
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

theorem safeSquare_ledger (a : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«safeSquare(i64)»
        [.int a] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«safeSquare(i64)»
    [.int a] St.empty r v St.empty_good done

/-! ### [ARITH-EFFECT-OPS] `try intDiv(a, b)` and `try (a % b)`: exact `ArithKind` -/

theorem tryIntDiv_in_range :
    observeResult EmittedSafetyMod.«tryIntDiv(i64,i64)» 10 3
      = some ⟨some (.int 0), some (.int 3), .none, 1⟩ := by kernel_rfl

theorem tryIntDiv_div_zero :
    observeResult EmittedSafetyMod.«tryIntDiv(i64,i64)» 10 0
      = some ⟨some (.int 2), some (.int 0), .divideByZero, 3⟩ := by kernel_rfl

theorem tryIntDiv_min_neg1_overflow :
    observeResult EmittedSafetyMod.«tryIntDiv(i64,i64)» (-9223372036854775808) (-1)
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

theorem tryIntDiv_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«tryIntDiv(i64,i64)»
        [.int a, .int b] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«tryIntDiv(i64,i64)»
    [.int a, .int b] St.empty r v St.empty_good done

theorem tryIntRem_in_range :
    observeResult EmittedSafetyMod.«tryIntRem(i64,i64)» 10 3
      = some ⟨some (.int 0), some (.int 1), .none, 1⟩ := by kernel_rfl

theorem tryIntRem_rem_zero :
    observeResult EmittedSafetyMod.«tryIntRem(i64,i64)» 10 0
      = some ⟨some (.int 2), some (.int 0), .remainderByZero, 3⟩ := by kernel_rfl

theorem tryIntRem_min_neg1_zero :
    observeResult EmittedSafetyMod.«tryIntRem(i64,i64)» (-9223372036854775808) (-1)
      = some ⟨some (.int 0), some (.int 0), .none, 1⟩ := by kernel_rfl

theorem tryIntRem_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«tryIntRem(i64,i64)»
        [.int a, .int b] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«tryIntRem(i64,i64)»
    [.int a, .int b] St.empty r v St.empty_good done

/-! ### [ARITH-EFFECT-OPS] [FLOAT-IEEE-RESULTS] `try (a % b)` on IEEE-754 binary64:
    `±0.0` divisors produce exact `RemainderByZero` (`@RemainderByZero.sgl + 16`),
    and nonzero remainders evaluate to exact binary64 bit patterns (`5.0 % 2.0 = 1.0`). -/

/-- `5.0` as IEEE-754 binary64 bits (`0x4014000000000000`). -/
def f64Five : Int := 4617315517961601024
/-- `2.0` as IEEE-754 binary64 bits (`0x4000000000000000`). -/
def f64Two : Int := 4611686018427387904
/-- `1.0` as IEEE-754 binary64 bits (`0x3ff0000000000000`). -/
def f64One : Int := 4607182418800017408
/-- `-0.0` as IEEE-754 binary64 bits (`0x8000000000000000`). -/
def f64NegZero : Int := -9223372036854775808

theorem tryFloatRem_in_range :
    observeResult EmittedSafetyMod.«tryFloatRem» f64Five f64Two
      = some ⟨some (.int 0), some (.int f64One), .none, 1⟩ := by kernel_rfl

theorem tryFloatRem_pos_zero :
    observeResult EmittedSafetyMod.«tryFloatRem» f64Five 0
      = some ⟨some (.int 2), some (.int 0), .remainderByZero, 3⟩ := by kernel_rfl

theorem tryFloatRem_neg_zero :
    observeResult EmittedSafetyMod.«tryFloatRem» f64Five f64NegZero
      = some ⟨some (.int 2), some (.int 0), .remainderByZero, 3⟩ := by kernel_rfl

theorem tryFloatRem_ledger (a b : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«tryFloatRem»
        [.int a, .int b] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«tryFloatRem»
    [.int a, .int b] St.empty r v St.empty_good done

/-! ### [ERR-MODEL-SEVEN] `tryMulAdd(a, b, c)`: `a * b + c` with one failure exit

The emitted counterpart of the plan's `first_fault_wins`: a fault in the multiply
ends the expression even when the mathematical `a * b + c` would fit, so no
operand is invented for the operator that failed. -/

def observeTry (a b c : Int) : Option ResultSeen :=
  observeResultAt 9 EmittedSafetyMod.«tryMulAdd(i64,i64,i64)» [.int a, .int b, .int c]

theorem tryMulAdd_in_range :
    observeTry 5 4 (-2) = some ⟨some (.int 0), some (.int 18), .none, 1⟩ := by kernel_rfl

/-- `2^32 * 2^31 = 2^63` overflows; adding `-1` would bring the sum back to `INT64_MAX`. -/
theorem tryMulAdd_first_fault_wins :
    observeTry 4294967296 2147483648 (-1) = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by
  kernel_rfl

theorem tryMulAdd_add_overflow :
    observeTry 1 9223372036854775807 1 = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by
  kernel_rfl

theorem tryMulAdd_add_underflow :
    observeTry (-9223372036854775808) 1 (-1) = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by
  kernel_rfl

theorem tryMulAdd_ledger (a b c : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 9 EmittedSafetyMod.«tryMulAdd(i64,i64,i64)»
        [.int a, .int b, .int c] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 9 EmittedSafetyMod.«tryMulAdd(i64,i64,i64)»
    [.int a, .int b, .int c] St.empty r v St.empty_good done

/-! ### [ERR-MODEL-SEVEN] `price` and `quoteCode`: a declared error set matched in full

`price` returns one of three declared cases. Each failure is its own case with its own
tag and carries the operands that failed; `quoteCode` reaches a different arm for each,
so the emitted code never folds one error into another or into a made-up price. -/

/-- A `Quote` block: `{ tag : i64 @ 0, first field @ 8, second field @ 16 }`. -/
structure QuoteSeen where
  tag : Option Val
  first : Option Val
  second : Option Val
  liveHeap : Nat
  deriving DecidableEq, Repr

def observePrice (a b stock : Int) : Option QuoteSeen :=
  match runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«price(i64,i64,i64)»
      [.int a, .int b, .int stock] St.empty with
  | .ok (.ptr blkIdx 0, after) => do
    let blk ← after.mem[blkIdx]?
    return ⟨lookupReg 0 blk.cells, lookupReg 8 blk.cells, lookupReg 16 blk.cells,
      (after.mem.filter fun b => b.heap && b.live).length⟩
  | _ => none

/-- The value `quoteCode` returns and the heap blocks still live afterwards. -/
def observeQuote (a b stock : Int) : Option (Int × Nat) :=
  match runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«quoteCode(i64,i64,i64)»
      [.int a, .int b, .int stock] St.empty with
  | .ok (.int n, after) => some (n, (after.mem.filter fun b => b.heap && b.live).length)
  | _ => none

theorem price_priced :
    observePrice 3 4 1 = some ⟨some (.int 0), some (.int 12), none, 1⟩ := by kernel_rfl

/-- `2^32 * 2^32` overflows: the case names both operands, not a product. -/
theorem price_overflowed_keeps_operands :
    observePrice 4294967296 4294967296 1 =
      some ⟨some (.int 1), some (.int 4294967296), some (.int 4294967296), 1⟩ := by kernel_rfl

/-- No stock is its own case, checked before the multiply, even when it would overflow. -/
theorem price_out_of_stock :
    observePrice 4294967296 4294967296 0 =
      some ⟨some (.int 2), some (.int 4294967296), none, 1⟩ := by kernel_rfl

theorem quoteCode_priced : observeQuote 3 4 1 = some (12, 0) := by kernel_rfl

theorem quoteCode_overflowed : observeQuote 4294967296 4294967296 1 = some (-1, 0) := by
  kernel_rfl

theorem quoteCode_out_of_stock : observeQuote 3 4 0 = some (-2, 0) := by kernel_rfl

theorem price_ledger (a b stock : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«price(i64,i64,i64)»
        [.int a, .int b, .int stock] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«price(i64,i64,i64)»
    [.int a, .int b, .int stock] St.empty r v St.empty_good done

theorem quoteCode_ledger (a b stock : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«quoteCode(i64,i64,i64)»
        [.int a, .int b, .int stock] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«quoteCode(i64,i64,i64)»
    [.int a, .int b, .int stock] St.empty r v St.empty_good done

/-! ### `main`: every checked step composed end to end

`main` threads `1 + 2`, `- 1`, `* 3`, squaring, `/ 2`, `% 5`, a float remainder
and `tryMulAdd` through nested `Result` matches into `quoteCode`: no step
faults, so it quotes `3`, and nothing it allocated outlives it. -/

/-- The value `main` returns and the heap blocks still live afterwards. -/
def observeMain : Option (Int × Nat) :=
  match runFn EmittedSafetyMod.module 16 EmittedSafetyMod.«main()» [] St.empty with
  | .ok (.int n, after) => some (n, (after.mem.filter fun b => b.heap && b.live).length)
  | _ => none

theorem main_quotes_three : observeMain = some (3, 0) := by kernel_rfl

theorem main_ledger (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 16 EmittedSafetyMod.«main()» [] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 16 EmittedSafetyMod.«main()» [] St.empty r v
    St.empty_good done

/-! ### `osp.any.str.union.ArithKind`: exact tag-to-name dispatch for `ArithKind` -/

def oneTag (tag : Int) : St :=
  St.empty.allocated false 8 0 [(0, .int tag)] .raw

theorem oneTag_good (tag : Int) : Good (oneTag tag) :=
  allocBlk_preserves false 8 0 [(0, .int tag)] .raw St.empty 0 _ rfl St.empty_good

def observeArithKindName (tag : Int) : Option Val :=
  match runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«osp.any.str.union.ArithKind(ptr,i64)»
      [.int 0, .ptr 0 0] (oneTag tag) with
  | .ok (v, _) => some v
  | .error _ => none

theorem arithKind_name_overflow :
    observeArithKindName 0 = some (.int EmittedSafetyMod.«global:.str.0») := by kernel_rfl

theorem arithKind_name_div_zero :
    observeArithKindName 1 = some (.int EmittedSafetyMod.«global:.str.1») := by kernel_rfl

theorem arithKind_name_rem_zero :
    observeArithKindName 2 = some (.int EmittedSafetyMod.«global:.str.2») := by kernel_rfl

theorem arithKind_name_ledger (tag : Int) (r : St) (v : Val)
    (done : runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«osp.any.str.union.ArithKind(ptr,i64)»
        [.int 0, .ptr 0 0] (oneTag tag) = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedSafetyMod.module 8 EmittedSafetyMod.«osp.any.str.union.ArithKind(ptr,i64)»
    [.int 0, .ptr 0 0] (oneTag tag) r v (oneTag_good tag) done

end EmittedSafetyChecks
