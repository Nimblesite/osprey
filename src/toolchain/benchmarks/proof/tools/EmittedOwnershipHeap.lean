/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-OWNERSHIP-RT] [MEM-OWNERSHIP-STATIC] How the compiled functions of `memory_ownership.c` are run in the memory of `TrackedHeap.lean`, and
   what each is for. `EmittedOwnershipSteps.lean` has the steps that are ownership's alone and `EmittedOwnershipRuntime.lean` says what whole
   functions do. `EmittedOwnRt` is generated on every run by `scripts/proof/ownership-runtime-ir-lean.sh`. -/
import TrackedHeap.Steps
import EmittedOwnRt
namespace EmittedOwnershipHeap
open LlvmSubset LlvmSubset.Placed TrackedHeap

/-! ### Running the compiled functions in it -/

/-- Something that is not proved here is called once more. -/
def handOver : M Unit := do
  match ← loadAt (.int 64) (.ptr 6 0) with
  | .int before => storeAt (.int 64) (.int (before + 1)) (.ptr 6 0)
  | _ => fault .badPointer

/-- `arc_release_zero_locked`, on the body at `q`: a fault unless the caller may touch the heap and the block has its one owner. -/
def reclaim (q : Int) : M Val := do
  match ← loadAt (.int 32) (.int (q - 8)) with
  | .int 1 => do handOver; pure (.int 0)
  | _ => fault .badArguments

/-- What the allocator answers about a size, a layout and whether the bytes have to be 0. -/
abbrev Allocator := Int → Int → Int → Int

/-- What the compiled functions call. All of it is stand-ins: the lock, the registry's tree, the reclaim, and `arc_alloc_locked`, which
    gives any answer and faults unless the caller may touch the heap. -/
def runtime (allocates : Allocator) (far : Int) (p : Nat) : CallFn := fun index args =>
  match args with
  | [] =>
    if Nat.beq index EmittedOwnRt.«heap_lock_shared» then turnLock .ownership true
    else if Nat.beq index EmittedOwnRt.«heap_unlock_shared» then turnLock .ownership false
    else fault .noFunction
  | [.int q] =>
    if Nat.beq index EmittedOwnRt.«arc_holds_far» then holdsFar far p q
    else if Nat.beq index EmittedOwnRt.«arc_release_zero_locked» then reclaim q
    else fault .noFunction
  | [.int size, .int layout, .int zero] =>
    if Nat.beq index EmittedOwnRt.«arc_alloc_locked» then do handOver; pure (.int (allocates size layout zero))
    else fault .noFunction
  | _ => fault .noFunction

/-- Call compiled function `index` on `args`, where `arc_holds_far` answers `far` about the address `p`. -/
def call (allocates : Allocator) (far : Int) (p : Nat) (index : Nat) (args : List Val) : M Val :=
  match EmittedOwnRt.module.funcs[index]? with
  | some ⟨entry :: rest⟩ => runBlocks (runtime allocates far p) 4 ⟨entry :: rest⟩ 20 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- An allocator for the functions that don't ask one. -/
def noMemory : Allocator := fun _ _ _ => 0

/-- That call in the heap `h`, by a caller that does not hold the lock. -/
def run (index : Nat) (args : List Val) (h : Heap) (p : Nat) (log : Trace) : Except Fault (Val × St) :=
  call noMemory h.far p index args (state .ownership h p (alone h) log)

/-- What is done with a block: a new version takes it (`osp_retain`), its owner frees it (`tracked_drop`), a handle gets a sharer
    (`osp_ownership_share`), or a fiber's snapshot holds it (`osp_mem_snapshot_hold`). -/
inductive Call where
  | take
  | free
  | share
  | hold

def Call.function : Call → Nat
  | .take => EmittedOwnRt.«osp_retain»
  | .free => EmittedOwnRt.«tracked_drop»
  | .share => EmittedOwnRt.«osp_ownership_share»
  | .hold => EmittedOwnRt.«osp_mem_snapshot_hold»

/-- The compiled functions, called in this order on the block with the body `p`. -/
def calls (far : Int) (p : Nat) : List Call → M Unit
  | [] => pure ()
  | what :: rest => do let _ ← call noMemory far p what.function [.int p]; calls far p rest

/-! ### What the functions are for

The count of a block: 1 one owner, 2 moving to a new version, 3 kept to the end of the run, `16 + n` a handle with `n` sharers beyond its first,
0 parked, negative pinned. -/

/-- A fiber's or a channel's handle: kind 6 (`EXTERN`), with a subtype from 2 up in the layout's second byte. -/
def isHandle (layout : Int) : Bool := decide (bitsOf layout % 2 ^ 8 = 6) && !decide (bitsOf layout / 2 ^ 9 % 2 ^ 7 = 0)

/-- One sharer more. The largest count pins the block for good. -/
def oneMore (count : Int) : Int := if count = 2147483647 then -1 else count + 1

/-- A handle's count with one sharer more: the first one takes it from 1 to 17. -/
def moreSharers (count : Int) : Int := if count = 1 then 17 else oneMore count

/-- A block that got a second owner is kept to the end of the run, and counted in the exit report. -/
def keptForGood (h : Heap) : Heap := { h with count := 3, mark := wrap 64 (h.mark + 1) }

/-- The heap once a new version took the block. -/
def taken (h : Heap) : Heap :=
  if h.count < 1 then h
  else if isHandle h.layout then { h with count := moreSharers h.count }
  else if h.count = 1 then { h with count := 2 }
  else if h.count = 2 then keptForGood h
  else h

/-- The heap once a handle got one more sharer. Any other block is one that the compiler should have refused. -/
def shared (h : Heap) : Heap :=
  if h.count < 1 then h
  else if isHandle h.layout then { h with count := moreSharers h.count }
  else if h.count = 3 then h
  else keptForGood h

/-- The heap once a fiber's snapshot holds the block. -/
def held (h : Heap) : Heap :=
  if h.count = 1 then { h with count := 17 }
  else if 16 < h.count then { h with count := oneMore h.count }
  else if h.count < 1 ∨ h.count = 3 then h
  else keptForGood h

/-- The heap once an owner freed the block. -/
def freed (h : Heap) : Heap :=
  if h.count = 1 then { h with handed := h.handed + 1 }
  else if h.count = 2 ∨ h.count = 17 then { h with count := 1 }
  else if 16 < h.count then { h with count := h.count - 1 }
  else h

/-- What one call makes of the heap. -/
def Call.leaves : Call → Heap → Heap
  | .take => taken
  | .free => freed
  | .share => shared
  | .hold => held

/-- The heap after those calls. -/
def after : List Call → Heap → Heap
  | [], h => h
  | what :: rest, h => after rest (what.leaves h)

/-- What `arc_request` answers and leaves behind. A size over 32 bits is refused, and so is a string without room for its last byte; a
    negative size asks for nothing. -/
def requested (allocates : Allocator) (h : Heap) (size layout zero : Int) : Int × Heap :=
  if size < 1 ∧ bitsOf layout % 2 ^ 8 = 7 then (0, h)
  else if 4294967295 < size then (0, h)
  else (allocates (if size < 0 then 0 else size) layout zero, { h with handed := h.handed + 1 })

/-! ### Ownership's own word, and `g_heap_mt` -/

section Memory
variable {h : Heap} {p : Nat} {mayTouch : Bool} {log : Trace}

theorem load_threads : loadAt (.int 32) (.int 65536) (state .ownership h p mayTouch log) =
    .ok (.int h.threads, state .ownership h p mayTouch (log.saw 0)) := by kernel_rfl
theorem load_kept : loadAt (.int 64) (.int 131072) (state .ownership h p true log) =
    .ok (.int h.mark, state .ownership h p true (log.saw 1)) := by kernel_rfl
theorem store_kept (v : Int) : storeAt (.int 64) (.int v) (.int 131072) (state .ownership h p true log) =
    .ok ((), state .ownership { h with mark := v } p true (log.saw 1)) := by kernel_rfl

end Memory
end EmittedOwnershipHeap
