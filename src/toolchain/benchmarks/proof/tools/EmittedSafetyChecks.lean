/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-SAFETY] [FAILURE-EXPLICIT] Theorems about the LLVM IR the Osprey
   compiler emits for `checkedAdd`, `checkedSub`, `checkedMul`, a squaring
   `checkedMul(a, a)` the two-operator expression `tryMulAdd` and the declared error set `price` / `quoteCode`
   (`src/osprey/examples/proof/safety/checked_arith.osp`).

   `EmittedSafetyMod` is generated on every run by `scripts/proof/safety-ir-lean.sh`
   from `osprey --llvm --memory=arc`. NO theorem here is about every input. Each one
   runs one function on ONE chosen set of numbers:
   - some chosen in-range inputs produce `Result.Success` (tag `0`) with the exact result;
   - some chosen overflowing inputs (`INT64_MAX + 1`, `INT64_MIN - 1`, `2^32 * 2^32`) produce
     typed `Result.Error` (tag `2`) whose boxed `ArithFault` holds the
     `@Overflow.sgl + 16` singleton address.
   That no input wraps silently is NOT proved here.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_alloc_tagged`, `osp_alloc_tagged_noinit`,
   `osp_mem_boot`, `osp_prof_boot`, `osp_release`) does what `LlvmSubset` says it does (`LlvmSubset/Runtime.lean`
   and the files beside it). `_test_gate_runtime-table` tests that description against the C runtime on scripted
   calls, and is not known to cover every call listed here. No theorem ties the description to the runtime. THE DESCRIPTION IS KNOWN TO BE WRONG in places: it says an allocation always succeeds, and the real `osp_alloc` returns NULL when memory runs out or the size is over 4294967295, after which this IR writes through address 0. So nothing here holds for a run in which an allocation fails.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import EmittedSafetySeen

namespace EmittedSafetyChecks
open LlvmSubset

/-! ### `checkedAdd` -/

-- WEAK: it only repeats the code.
theorem safeAdd_in_range :
    observeResult EmittedSafetyMod.«safeAdd(i64,i64)» 10 20
      = some ⟨some (.int 0), some (.int 30), .none, 1⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem safeAdd_overflow_pos :
    observeResult EmittedSafetyMod.«safeAdd(i64,i64)» 9223372036854775807 1
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem safeAdd_overflow_neg :
    observeResult EmittedSafetyMod.«safeAdd(i64,i64)» (-9223372036854775808) (-1)
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

/-! ### `checkedSub` -/

-- WEAK: it only repeats the code.
theorem safeSub_in_range :
    observeResult EmittedSafetyMod.«safeSub(i64,i64)» 50 8
      = some ⟨some (.int 0), some (.int 42), .none, 1⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem safeSub_overflow :
    observeResult EmittedSafetyMod.«safeSub(i64,i64)» (-9223372036854775808) 1
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

/-! ### `checkedMul` -/

-- WEAK: it only repeats the code.
theorem safeMul_in_range :
    observeResult EmittedSafetyMod.«safeMul(i64,i64)» 6 7
      = some ⟨some (.int 0), some (.int 42), .none, 1⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem safeMul_overflow :
    observeResult EmittedSafetyMod.«safeMul(i64,i64)» 4294967296 4294967296
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

/-! ### `checkedMul(a, a)`: squaring, on two chosen numbers only -/

-- WEAK: it only repeats the code.
theorem safeSquare_in_range :
    observeArgs EmittedSafetyMod.«safeSquare(i64)» [.int (-3037000499)]
      = some ⟨some (.int 0), some (.int 9223372030926249001), .none, 1⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem safeSquare_overflow :
    observeArgs EmittedSafetyMod.«safeSquare(i64)» [.int 3037000500]
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

/-! ### [ARITH-EFFECT-OPS] `try intDiv(a, b)` and `try (a % b)`: exact `ArithKind` -/

-- WEAK: it only repeats the code.
theorem tryIntDiv_in_range :
    observeResult EmittedSafetyMod.«tryIntDiv(i64,i64)» 10 3
      = some ⟨some (.int 0), some (.int 3), .none, 1⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryIntDiv_div_zero :
    observeResult EmittedSafetyMod.«tryIntDiv(i64,i64)» 10 0
      = some ⟨some (.int 2), some (.int 0), .divideByZero, 3⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryIntDiv_min_neg1_overflow :
    observeResult EmittedSafetyMod.«tryIntDiv(i64,i64)» (-9223372036854775808) (-1)
      = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by kernel_rfl

-- WEAK: it only repeats the code.
theorem tryIntRem_in_range :
    observeResult EmittedSafetyMod.«tryIntRem(i64,i64)» 10 3
      = some ⟨some (.int 0), some (.int 1), .none, 1⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryIntRem_rem_zero :
    observeResult EmittedSafetyMod.«tryIntRem(i64,i64)» 10 0
      = some ⟨some (.int 2), some (.int 0), .remainderByZero, 3⟩ := by kernel_rfl

-- WEAK: it only repeats the code.
theorem tryIntRem_min_neg1_zero :
    observeResult EmittedSafetyMod.«tryIntRem(i64,i64)» (-9223372036854775808) (-1)
      = some ⟨some (.int 0), some (.int 0), .none, 1⟩ := by kernel_rfl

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

-- WEAK: it only repeats the code.
theorem tryFloatRem_in_range :
    observeResult EmittedSafetyMod.«tryFloatRem» f64Five f64Two
      = some ⟨some (.int 0), some (.int f64One), .none, 1⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryFloatRem_pos_zero :
    observeResult EmittedSafetyMod.«tryFloatRem» f64Five 0
      = some ⟨some (.int 2), some (.int 0), .remainderByZero, 3⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryFloatRem_neg_zero :
    observeResult EmittedSafetyMod.«tryFloatRem» f64Five f64NegZero
      = some ⟨some (.int 2), some (.int 0), .remainderByZero, 3⟩ := by kernel_rfl

/-! ### [ERR-MODEL-SEVEN] `tryMulAdd(a, b, c)`: `a * b + c` with one failure exit

The emitted counterpart of the plan's `first_fault_wins`: a fault in the multiply
ends the expression even when the mathematical `a * b + c` would fit, so no
operand is invented for the operator that failed. -/

def observeTry (a b c : Int) : Option ResultSeen :=
  observeResultAt 9 EmittedSafetyMod.«tryMulAdd(i64,i64,i64)» [.int a, .int b, .int c]

-- WEAK: it only checks picked inputs.
theorem tryMulAdd_in_range :
    observeTry 5 4 (-2) = some ⟨some (.int 0), some (.int 18), .none, 1⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
/-- `2^32 * 2^31 = 2^63` overflows; adding `-1` would bring the sum back to `INT64_MAX`. -/
theorem tryMulAdd_first_fault_wins :
    observeTry 4294967296 2147483648 (-1) = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryMulAdd_add_overflow :
    observeTry 1 9223372036854775807 1 = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem tryMulAdd_add_underflow :
    observeTry (-9223372036854775808) 1 (-1) = some ⟨some (.int 2), some (.int 0), .overflow, 3⟩ := by
  kernel_rfl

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
  match runFn EmittedSafetyMod.module 24 EmittedSafetyMod.«price(i64,i64,i64)»
      [.int a, .int b, .int stock] St.empty with
  | .ok (.ptr blkIdx 0, after) => do
    let blk ← after.mem[blkIdx]?
    return ⟨lookupReg 0 blk.cells, lookupReg 8 blk.cells, lookupReg 16 blk.cells,
      (after.mem.filter fun b => b.heap && b.live).length⟩
  | _ => none

/-- The value `quoteCode` returns and the heap blocks still live afterwards. -/
def observeQuote (a b stock : Int) : Option (Int × Nat) :=
  match runFn EmittedSafetyMod.module 24 EmittedSafetyMod.«quoteCode(i64,i64,i64)»
      [.int a, .int b, .int stock] St.empty with
  | .ok (.int n, after) => some (n, (after.mem.filter fun b => b.heap && b.live).length)
  | _ => none

-- WEAK: it only repeats the code.
theorem price_priced :
    observePrice 3 4 1 = some ⟨some (.int 0), some (.int 12), none, 1⟩ := by kernel_rfl

-- WEAK: it only repeats the code.
/-- `2^32 * 2^32` overflows: the case names both operands, not a product. -/
theorem price_overflowed_keeps_operands :
    observePrice 4294967296 4294967296 1 =
      some ⟨some (.int 1), some (.int 4294967296), some (.int 4294967296), 1⟩ := by kernel_rfl

-- WEAK: it only repeats the code.
/-- No stock is its own case, checked before the multiply, even when it would overflow. -/
theorem price_out_of_stock :
    observePrice 4294967296 4294967296 0 =
      some ⟨some (.int 2), some (.int 4294967296), none, 1⟩ := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem quoteCode_priced : observeQuote 3 4 1 = some (12, 0) := by kernel_rfl

-- WEAK: it only checks picked inputs.
theorem quoteCode_overflowed : observeQuote 4294967296 4294967296 1 = some (-1, 0) := by
  kernel_rfl

-- WEAK: it only checks picked inputs.
theorem quoteCode_out_of_stock : observeQuote 3 4 0 = some (-2, 0) := by kernel_rfl

/-! ### `main`: every checked step composed end to end

`main` threads `1 + 2`, `- 1`, `* 3`, squaring, `/ 2`, `% 5`, a float remainder
and `tryMulAdd` through nested `Result` matches into `quoteCode`: no step
faults, so it quotes `3`, and nothing it allocated outlives it. -/

/-- The value `main` returns and the heap blocks still live afterwards. -/
def observeMain : Option (Int × Nat) :=
  match runFn EmittedSafetyMod.module 100 EmittedSafetyMod.«main()» [] St.empty with
  | .ok (.int n, after) => some (n, (after.mem.filter fun b => b.heap && b.live).length)
  | _ => none

theorem main_quotes_three : observeMain = some (3, 0) := by kernel_rfl

end EmittedSafetyChecks
