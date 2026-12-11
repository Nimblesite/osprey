/- [ERR-MODEL-SEVEN] Theorems on the hand-written IR of the planned lowerings of `try`,
   `?:`, a declared `error type` and `spawn(deadline:)` (`compare/planned.ll`),
   translated by `ir_lean` into `PlannedIR`. Concrete theorems are
   `kernel_rfl` and replay in Osprey's own kernels with no axioms; the ledger theorems
   cover every input. The compiler does not emit this IR yet: these theorems are the
   obligations its lowering must meet. -/
import LlvmSubset
import PlannedIR

namespace PlannedChecks
open LlvmSubset

/-- What a caller can see of a `Result<int, ArithFault>` block, and the live heap. -/
structure Seen where
  tag : Option Val
  value : Option Val
  kind : Option Val
  liveHeap : Nat
  deriving DecidableEq, Repr

def observe (fn : Nat) (args : List Int) : Option Seen :=
  match runFn PlannedIR.module 16 fn (args.map .int) St.empty with
  | .ok (.ptr blk 0, after) => do
    let b ← after.mem[blk]?
    return ⟨b.cells.lookup 8, b.cells.lookup 0, b.cells.lookup 16,
      (after.mem.filter fun b => b.heap && b.live).length⟩
  | _ => none

/-- The value an `int`-returning function gives, and the heap left live. -/
def answer (fn : Nat) (args : List Int) : Option (Int × Nat) :=
  match runFn PlannedIR.module 16 fn (args.map .int) St.empty with
  | .ok (.int n, after) => some (n, (after.mem.filter fun b => b.heap && b.live).length)
  | _ => none

def success (v : Int) : Option Seen := some ⟨some (.int 0), some (.int v), none, 1⟩
def failure (kind : Int) : Option Seen := some ⟨some (.int 1), none, some (.int kind), 1⟩

def share := PlannedIR.«share_try»
def blend := PlannedIR.«blend_try»
def rem := PlannedIR.«remainder_try»

-- Rule 3: the kind is fixed by the operator.
theorem share_divides : observe share [10, 3] = success 3 := by kernel_rfl
theorem share_truncates_toward_zero : observe share [-7, 2] = success (-3) := by kernel_rfl
theorem share_by_zero_is_divide_by_zero : observe share [10, 0] = failure 1 := by kernel_rfl
theorem share_least_by_minus_one_is_overflow :
    observe share [-9223372036854775808, -1] = failure 0 := by kernel_rfl
theorem share_least_by_one_is_exact :
    observe share [-9223372036854775808, 1] = success (-9223372036854775808) := by kernel_rfl

-- blend(a, b, c, d) = intDiv(a * b + c, d - a) % (b + c)
theorem blend_exact : observe blend [2, 3, 4, 5] = success 3 := by kernel_rfl
/-- The product's overflow alone is caught: nothing after it would fault. -/
theorem blend_product_overflow :
    observe blend [4294967296, 2147483648, 0, 4294967297] = failure 0 := by kernel_rfl
/-- `2^32 * 2^31` overflows even though adding `-1` would bring it back in range:
    the first fault wins and no wrapped product is used. -/
theorem blend_first_fault_wins :
    observe blend [4294967296, 2147483648, -1, 0] = failure 0 := by kernel_rfl
theorem blend_divide_by_zero : observe blend [5, 1, 1, 5] = failure 1 := by kernel_rfl
theorem blend_remainder_by_zero : observe blend [1, 2, -2, 3] = failure 2 := by kernel_rfl
/-- The division faults first, so the remainder's zero divisor is never reached. -/
theorem blend_division_before_remainder : observe blend [5, 1, -1, 5] = failure 1 := by kernel_rfl
theorem blend_quotient_overflow :
    observe blend [1, -9223372036854775807, -1, 0] = failure 0 := by kernel_rfl
/-- Anything `% -1` is `0` and raises nothing, the least integer included. -/
-- `%` on its own: a zero divisor is its own kind, and `MIN % -1` is 0, not a fault.
theorem remainder_least_by_minus_one_is_zero :
    observe rem [-9223372036854775808, -1] = success 0 := by kernel_rfl
theorem remainder_least_by_zero_is_remainder_by_zero :
    observe rem [-9223372036854775808, 0] = failure 2 := by kernel_rfl
theorem remainder_takes_the_dividend_sign : observe rem [-7, 6] = success (-1) := by kernel_rfl
theorem blend_remainder : observe blend [3, 2, 1, 4] = success 1 := by kernel_rfl
/-- The remainder takes the sign of the dividend: `-7 % 6 = -1`. -/
theorem blend_negative_remainder : observe blend [-3, 5, 1, -1] = success (-1) := by kernel_rfl

-- Rule 6: `?:` reads the value on Success and the fallback only on Failure; the block is freed.
theorem or_zero_success : answer PlannedIR.«blendOrZero» [2, 3, 4, 5] = some (3, 0) := by kernel_rfl
theorem or_zero_failure : answer PlannedIR.«blendOrZero» [5, 1, 1, 5] = some (0, 0) := by kernel_rfl

-- Rule 7: each kind reaches its own arm; the block is freed on every path.
theorem report_success : answer PlannedIR.«report» [2, 3, 4, 5] = some (3, 0) := by kernel_rfl
theorem report_overflow :
    answer PlannedIR.«report» [4294967296, 2147483648, 0, 4294967297] = some (-1, 0) := by kernel_rfl
theorem report_divide_by_zero : answer PlannedIR.«report» [5, 1, 1, 5] = some (-2, 0) := by kernel_rfl
theorem report_remainder_by_zero : answer PlannedIR.«report» [1, 2, -2, 3] = some (-3, 0) := by kernel_rfl

theorem blend_ledger (a b c d : Int) (r : St) (v : Val)
    (done : runFn PlannedIR.module 16 PlannedIR.«blend_try» [.int a, .int b, .int c, .int d] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger PlannedIR.module 16 PlannedIR.«blend_try» [.int a, .int b, .int c, .int d] St.empty r v
    St.empty_good done

theorem report_ledger (a b c d : Int) (r : St) (v : Val)
    (done : runFn PlannedIR.module 16 PlannedIR.«report» [.int a, .int b, .int c, .int d] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger PlannedIR.module 16 PlannedIR.«report» [.int a, .int b, .int c, .int d] St.empty r v
    St.empty_good done

/-! ### Rule 7: `error type LoadError = Fault { fault: ArithFault } | Parse { at: int }` -/

/-- The `LoadError` a `Failure` carries: its case and payload, and the live heap. -/
def loadError (raw parts : Int) : Option (Option Val × Option Val × Nat) :=
  match runFn PlannedIR.module 16 PlannedIR.«load» [.int raw, .int parts] St.empty with
  | .ok (.ptr blk 0, after) => do
    let r ← after.mem[blk]?
    let some (.ptr eblk 0) := r.cells.lookup 16 | none
    let e ← after.mem[eblk]?
    return (e.cells.lookup 0, e.cells.lookup 8, (after.mem.filter fun b => b.heap && b.live).length)
  | _ => none

theorem load_passes_success_through :
    observe PlannedIR.«load» [10, 3] = success 3 := by kernel_rfl
/-- A parse failure keeps where it failed. -/
theorem load_parse_keeps_position :
    loadError (-7) 3 = some (some (.int 1), some (.int (-7)), 2) := by kernel_rfl
/-- `mapError` wraps the arithmetic fault, keeps its kind and frees the inner `Result`. -/
theorem load_wraps_divide_by_zero :
    loadError 10 0 = some (some (.int 0), some (.int 1), 2) := by kernel_rfl

theorem describe_success : answer PlannedIR.«describe» [10, 3] = some (3, 0) := by kernel_rfl
theorem describe_divide_by_zero : answer PlannedIR.«describe» [10, 0] = some (-2, 0) := by kernel_rfl
theorem describe_parse : answer PlannedIR.«describe» [-7, 3] = some (-4, 0) := by kernel_rfl

theorem describe_ledger (raw parts : Int) (r : St) (v : Val)
    (done : runFn PlannedIR.module 16 PlannedIR.«describe» [.int raw, .int parts] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger PlannedIR.module 16 PlannedIR.«describe» [.int raw, .int parts] St.empty r v
    St.empty_good done

/-! ### Rule 12: `spawn(deadline: d) collatz(n, 0)` -/

/-- The fiber context: the runtime's tick @0 and the deadline @8, outside the heap. -/
def fiberAt (tick deadline : Int) : St :=
  St.empty.allocated false 16 0 [(0, .int tick), (8, .int deadline)] .raw

def stepsAt (n tick deadline : Int) : Option Int :=
  match runFn PlannedIR.module 80 PlannedIR.«steps» [.int n, .ptr 0 0] (fiberAt tick deadline) with
  | .ok (.int v, after) => if (after.mem.filter fun b => b.heap && b.live).length = 0 then some v else none
  | _ => none

theorem collatz_two_before_deadline : stepsAt 2 0 10 = some 1 := by kernel_rfl
theorem collatz_four_before_deadline : stepsAt 4 9 10 = some 2 := by kernel_rfl
theorem collatz_one_is_done : stepsAt 1 9 10 = some 0 := by kernel_rfl
/-- At the deadline the fiber stops and the awaiter gets `Failure`, not a hang. -/
theorem collatz_at_deadline : stepsAt 7 10 10 = some (-1) := by kernel_rfl
theorem collatz_past_deadline : stepsAt 7 11 10 = some (-1) := by kernel_rfl

def targets : Term → List Nat
  | .br dest _ => [dest]
  | .condBr _ yes _ no _ => [yes, no]
  | .switch _ fallback _ arms => fallback :: arms.map (·.2.1)
  | _ => []

def hasConstant (entry : Block) (reg : Nat) (value : Int) : Bool :=
  entry.body.any fun
  | .const dest actual => dest == reg && actual == value
  | _ => false

/-- `address` is the context plus `offset` bytes, computed in the entry block. -/
def contextField (entry : Block) (context address : Nat) (offset : Int) : Bool :=
  entry.body.any fun
  | .gep dest (.int 8) base [.reg off] => dest == address && base == context && hasConstant entry off offset
  | _ => false

/-- `block` stores 1 at byte 8 of the block it returns. -/
def setsTag (entry : Block) (block : Block) (returned : Nat) : Bool :=
  block.body.any fun
  | .store (.int 64) value to => hasConstant entry value 1 && block.body.any fun
    | .gep address (.int 8) base [.reg off] =>
      address == to && base == returned && hasConstant entry off 8
    | _ => false
  | _ => false

/-- The expiry edge returns a block whose tag, at byte 8, is 1: `Failure`. -/
def exitsExpired (blocks : List Block) (entry : Block) (index : Nat) : Bool :=
  match blocks[index]? with
  | some block =>
    match block.term with
    | .ret (some returned) => setsTag entry block returned
    | _ => false
  | none => false

/-- A poll: the block loads the tick at byte 0 of the context and the deadline at byte 8,
    branches on `tick <u deadline`, and its false edge is the expiry exit. -/
def polls (blocks : List Block) (entry : Block) (context : Nat) (block : Block) : Bool :=
  match block.term with
  | .condBr condition _ _ expired _ => exitsExpired blocks entry expired && block.body.any fun
    | .icmp dest .ult (.int 64) tick deadline => dest == condition && block.body.any (fun
      | .load loaded (.int 64) address => loaded == tick && address == context
      | _ => false) && block.body.any fun
      | .load loaded (.int 64) address => loaded == deadline && contextField entry context address 8
      | _ => false
    | _ => false
  | _ => false

def unpolledTargets (blocks : List Block) (entry : Block) (context index : Nat) : List Nat :=
  match blocks[index]? with
  | some block => if polls blocks entry context block then [] else targets block.term
  | none => []

def reaches (next : Nat → List Nat) (origin : Nat) : Nat → Nat → Bool
  | 0, index => index == origin
  | fuel + 1, index => index == origin || (next index).any (reaches next origin fuel)

/-- Some cycle of the control-flow graph avoids every poll. -/
def cycleWithoutPoll (f : Func) : Bool :=
  match f.blocks.head?, f.blocks.head?.bind (·.params[1]?) with
  | some entry, some context =>
    let next := unpolledTargets f.blocks entry context
    (List.range f.blocks.length).any fun index =>
      (next index).any (reaches next index f.blocks.length)
  | _, _ => true

theorem every_cycle_polls :
    (PlannedIR.module.funcs[PlannedIR.«collatz_deadline»]?).map cycleWithoutPoll = some false := by
  kernel_rfl

end PlannedChecks
