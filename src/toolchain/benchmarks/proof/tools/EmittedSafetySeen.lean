/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-SAFETY] What the theorems about checked arithmetic look at once a call is over: the `Result` it answers,
   the kind of fault in it and the heap blocks that are left. `EmittedSafetyChecks.lean` runs the emitted code on
   chosen numbers, `EmittedArithmeticExact.lean` on every pair. The theorems here say that the emitted code gives each
   kind its own name.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_alloc_tagged`, `osp_alloc_tagged_noinit`,
   `osp_mem_boot`, `osp_prof_boot`, `osp_release`) does what `LlvmSubset` says it does (`LlvmSubset/Runtime.lean`
   and the files beside it). `_test_gate_runtime-table` tests that description against the C runtime on scripted
   calls, and is not known to cover every call listed here. No theorem ties the description to the runtime. THE DESCRIPTION IS KNOWN TO BE WRONG in places: it says an allocation always succeeds, and the real `osp_alloc` returns NULL when memory runs out or the size is over 4294967295, after which this IR writes through address 0. So nothing here holds for a run in which an allocation fails.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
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

/-- What the theorems see of a run that is over. -/
def seen : Except Fault (Val × St) → Option ResultSeen
  | .ok (.ptr blkIdx 0, after) => do
    let blk ← after.mem[blkIdx]?
    let tag := lookupReg 8 blk.cells
    let value := lookupReg 0 blk.cells
    let faultKind := arithFaultKind after.mem (lookupReg 16 blk.cells)
    let liveHeap := (after.mem.filter fun b => b.heap && b.live).length
    return ⟨tag, value, faultKind, liveHeap⟩
  | _ => none

def observeResultAt (fuel fnIdx : Nat) (args : List Val) : Option ResultSeen :=
  seen (runFn EmittedSafetyMod.module fuel fnIdx args St.empty)

def observeArgs (fnIdx : Nat) (args : List Val) : Option ResultSeen :=
  observeResultAt 8 fnIdx args

def observeResult (fnIdx : Nat) (a b : Int) : Option ResultSeen :=
  observeArgs fnIdx [.int a, .int b]

/-! ### `osp.any.str.union.ArithKind`: exact tag-to-name dispatch for `ArithKind` -/

def oneTag (tag : Int) : St :=
  St.empty.allocated false 8 0 [(0, .int tag)] .raw

def observeArithKindName (tag : Int) : Option Val :=
  match runFn EmittedSafetyMod.module 8 EmittedSafetyMod.«osp.any.str.union.ArithKind(ptr,i64)»
      [.int 0, .ptr 0 0] (oneTag tag) with
  | .ok (v, _) => some v
  | .error _ => none

-- WEAK: it only repeats the code.
theorem arithKind_name_overflow :
    observeArithKindName 0 = some (.int EmittedSafetyMod.«global:.str.0») := by kernel_rfl

-- WEAK: it only repeats the code.
theorem arithKind_name_div_zero :
    observeArithKindName 1 = some (.int EmittedSafetyMod.«global:.str.1») := by kernel_rfl

-- WEAK: it only repeats the code.
theorem arithKind_name_rem_zero :
    observeArithKindName 2 = some (.int EmittedSafetyMod.«global:.str.2») := by kernel_rfl

end EmittedSafetyChecks
