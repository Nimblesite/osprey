/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-EMITTED] Theorems about the functions the compiler emitted for
   single_owner.test.osp. `Emitted` is generated on every run by
   scripts/proof/ir-lean.sh from the compiler's own IR, so each statement is
   about the code that would run, for every input at once.

   WHAT THIS IS ABOUT: the IR the compiler emits for the programs named above. Not the compiler on other programs,
   and not the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: each runtime call in that IR (`osp_alloc`, `osp_alloc_tagged`, `osp_alloc_tagged_noinit`,
   `osp_ownership_free`, `osp_string_compare`, `osp_string_concat`, `osp_string_concat_parts`, `osp_strlen`,
   `osprey_list_append_of`, `osprey_list_append_take`, `osprey_list_append_take_owned`,
   `osprey_list_builder_new_of`, `osprey_list_builder_push_borrowed`, `osprey_list_builder_seal`,
   `osprey_list_empty`, `osprey_list_get`, `osprey_list_length`, `sprintf_i64`) does what `LlvmSubset` says it does
   (`LlvmSubset/Runtime.lean` and the files beside it). `_test_gate_runtime-table` tests that description against
   the C runtime on scripted calls, and is not known to cover every call listed here. No theorem ties the
   description to the runtime.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import Emitted
namespace EmittedOwnership
open LlvmSubset

/-- What a caller can see when a call returns: the object the result points
    at, every heap object still alive, and how many were freed. Allocation
    numbers are left out, so the statements survive a change in how many
    stack slots the compiler reserves. -/
structure Seen where
  result : Option Obj
  live : List Obj
  freed : Nat
  deriving DecidableEq, Repr

def objectAt (mem : Mem) : Val → Option Obj
  | .ptr b 0 => (mem[b]?).map (·.obj)
  | _ => none

def seen : Val × St → Seen := fun (v, s) =>
  let heap := s.mem.filter (fun (b : Blk) => b.heap)
  ⟨objectAt s.mem v, (heap.filter (·.live)).map (·.obj), (heap.filter (!·.live)).length⟩

/-- A state holding the heap objects `objs`, each owned by the caller, at
    allocations 0, 1, ... in order. -/
def holding : List (Nat × Obj) → St → St
  | [], s => s
  | (size, obj) :: rest, s =>
    holding rest (s.allocated true size 0 [] obj)

/-- Memory holding one list the caller owns, at allocation 0. -/
def oneList (xs : List Val) (managed : Bool) : St :=
  holding [(0, .list xs managed false)] St.empty

theorem holding_good (objs : List (Nat × Obj)) : ∀ {s : St}, Good s → Good (holding objs s) := by
  induction objs with
  | nil => intro s good; exact good
  | cons obj rest ih => intro s good; exact ih (St.allocated_good good true obj.1 0 [] obj.2)

/-- The call to the emitted function `index` ends, its caller sees `result`, and
    nothing on the way, the runtime's own steps included, read, wrote or freed
    an allocation after it was freed. -/
def Answers (fuel index : Nat) (args : List Val) (start : St) (result : Seen) : Prop :=
  ∃ v next, runFn Emitted.module fuel index args start = .ok (v, next) ∧ seen (v, next) = result ∧
    OwnershipLedger.Clean next.log

/-- `fn grow(xs, x) = listAppend(xs, x)` over scalars: for every list and
    every element, the emitted code returns the longer list, frees the old
    one exactly once, and leaves nothing else alive.
    FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION. THE MODEL IS WRONG HERE:
    `extListAppendTake` (LlvmSubset/Runtime.lean) always makes a new list and frees the
    old one. The shipped `osprey_list_append_take` (list_runtime.c) appends in place to a
    list with one owner and frees nothing: a driver got the same pointer back on 39 of
    40 calls. "Frees the old one once" is true of the model, not of the runtime. -/
theorem growScalar (xs : List Val) (x : Int) :
    Answers 4 Emitted.«grow(ptr,i64)» [.ptr 0 0, .int x] (oneList xs false)
      ⟨some (.list (xs ++ [.int x]) false false), [.list (xs ++ [.int x]) false false], 1⟩ :=
  answers_by_ledger seen (holding_good _ St.empty_good) (by kernel_rfl)

/-- The same function over managed elements: the element moves into the new
    list and is not freed with the old one.
    FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION. THE MODEL IS WRONG HERE:
    `extListAppendTake` (LlvmSubset/Runtime.lean) always makes a new list and frees the
    old one. The shipped `osprey_list_append_take` (list_runtime.c) appends in place to a
    list with one owner and frees nothing: a driver got the same pointer back on 39 of
    40 calls. "Frees the old one once" is true of the model, not of the runtime. -/
theorem growManaged (xs : List Val) :
    Answers 4 Emitted.«grow(ptr,ptr)» [.ptr 0 0, .ptr 1 0] (holding [(0, .list xs true false), (8, .raw)] St.empty)
      ⟨some (.list (xs ++ [.ptr 1 0]) true false), [.raw, .list (xs ++ [.ptr 1 0]) true false], 1⟩ :=
  answers_by_ledger seen (holding_good _ St.empty_good) (by kernel_rfl)

/-- `growWhen(xs, x, enabled)`: on the growing path the old list is freed
    once and the new one returned; on the other path the list comes back
    untouched and nothing is freed.
    FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION. THE MODEL IS WRONG HERE:
    `extListAppendTake` (LlvmSubset/Runtime.lean) always makes a new list and frees the
    old one. The shipped `osprey_list_append_take` (list_runtime.c) appends in place to a
    list with one owner and frees nothing: a driver got the same pointer back on 39 of
    40 calls. "Frees the old one once" is true of the model, not of the runtime. -/
theorem growWhen (xs : List Val) (x : Int) (enabled : Bool) :
    Answers 16 Emitted.«growWhen(ptr,i64,i1)» [.ptr 0 0, .int x, .int (if enabled then 1 else 0)] (oneList xs false)
      (if enabled then ⟨some (.list (xs ++ [.int x]) false false), [.list (xs ++ [.int x]) false false], 1⟩
        else ⟨some (.list xs false false), [.list xs false false], 0⟩) := by
  cases enabled <;> exact answers_by_ledger seen (holding_good _ St.empty_good) (by kernel_rfl)

end EmittedOwnership
