/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [MEM-OWNERSHIP-STATIC-VERIFICATION-COMPILER] The compiled update consumes a Wide record.
   Four distinct managed leaves represent item, names, old label and new label.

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
import Emitted
namespace OwnershipRecord
open LlvmSubset

def seed (n : Int) : St := Id.run do
  let leaf (s : St) := s.allocated true 8 0 [] .raw
  let t := leaf (leaf (leaf (leaf St.empty)))
  return t.allocated true 40 3585 [(0, .int 0), (8, .ptr 0 0), (16, .ptr 1 0),
    (24, .ptr 2 0), (32, .int n)] .raw

def observe (n : Int) : Option (List Bool × List (Option Val) × List Bool) :=
  match runFn Emitted.module 12 Emitted.«relabel(ptr,ptr)» [.ptr 4 0, .ptr 3 0] (seed n) with
  | .ok (result@(.ptr b 0), t) => do
    let record ← t.mem[b]?
    let (_, freed) ← (freeVal 12 result t).toOption
    return ((t.mem.filter (·.heap)).map (·.live),
      [0, 8, 16, 24, 32].map (fun offset => record.cells.lookup offset),
      (freed.mem.filter (·.heap)).map (·.live))
  | _ => none

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
theorem compiledRelabel (n : Int) : observe n =
    some ([true, true, false, true, false, true],
      [some (.int 0), some (.ptr 0 0), some (.ptr 1 0), some (.ptr 3 0), some (.int n)],
      [false, false, false, false, false, false]) := by
  kernel_rfl

/-- The specialized generic identity returns its input allocation alive, with
    every caller-supplied cell unchanged and no additional heap blocks. -/
def identityResult (cells : List (Nat × Val)) : Except Fault (Val × List (Bool × List (Nat × Val))) := do
  let t := St.empty.allocated true 8 0 cells .raw
  let (result, after) ← runFn Emitted.module 4 Emitted.«keep(ptr)» [.ptr 0 0] t
  return (result, (after.mem.filter (·.heap)).map fun b => (b.live, b.cells))

-- WEAK: it only repeats the code.
theorem compiledIdentity (cells : List (Nat × Val)) : identityResult cells =
    .ok (.ptr 0 0, [(true, cells)]) := by kernel_rfl

/-- The record owns a name and a nested box. The caller may place arbitrary
    bytes, represented as cells, in the returned name allocation. -/
def fieldResult (cells : List (Nat × Val)) (health : Int) : Except Fault (Val × List Bool × Option (List (Nat × Val))) := Id.run do
  let t := St.empty.allocated true 8 0 cells .raw
  let t := t.allocated true 8 0 [] .raw
  let t := t.allocated true 16 513 [(8, .ptr 1 0)] .raw
  let t := t.allocated true 32 1537 [(8, .ptr 0 0), (16, .ptr 2 0), (24, .int health)] .raw
  return (runFn Emitted.module 8 Emitted.«foeName(ptr)» [.ptr 3 0] t).map fun (v, (r : St)) =>
    (v, (r.mem.filter (·.heap)).map (·.live), (r.mem[0]?).map (·.cells))

-- WEAK: it only repeats the code.
theorem compiledFieldTake (cells : List (Nat × Val)) (health : Int) :
    fieldResult cells health = .ok (.ptr 0 0, [true, false, false, false], some cells) := by
  kernel_rfl

/-- The field transfer must load and clear the same field, free the parent read
    from its owner slot (behind the exit null test, so a moved owner is never
    freed), then return the loaded pointer (#507). -/
def fieldTransfer (f : Func) : Bool :=
  match f.blocks with
  | [⟨[arg], [.const _ _, .const nullReg 0, .const index 0, .alloca owner .ptr,
       .store .ptr nilEntry slot, .store .ptr input saved, .cast base .bitcast .ptr record .ptr,
       .gep addr (.struct [.int 64, .ptr, .ptr, .int 64]) src [.reg first, .const 1],
       .load name .ptr readAt, .store .ptr nilField cleared, .load parent .ptr fromSlot,
       .icmp test .ne .ptr tested nilTest],
       .condBr cond 1 [] 2 []⟩,
     ⟨[], [.call none (.ext .osp_ownership_free) [dropped]], .br 2 []⟩,
     ⟨[], [.store .ptr nilExit retired], .ret (some returned)⟩] =>
    nullReg == nilEntry && nullReg == nilField && nullReg == nilTest && nullReg == nilExit &&
    owner == slot && owner == saved && owner == fromSlot && owner == retired && arg == input &&
    arg == record && base == src && index == first && addr == readAt &&
    addr == cleared && parent == tested && test == cond && parent == dropped && name == returned
  | _ => false

-- WEAK: it only repeats the code.
theorem compiledFieldTransfer :
    (Emitted.module.funcs[Emitted.«foeName(ptr)»]?).map fieldTransfer = some true := by kernel_rfl

end OwnershipRecord
