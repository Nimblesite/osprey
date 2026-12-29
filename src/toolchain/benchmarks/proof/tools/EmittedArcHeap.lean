/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-ARC] [GC-ARC-PERCEUS] How the ARC runtime's compiled functions are run in the memory of `TrackedHeap.lean`, and what each is
   for. `EmittedArcSteps.lean` has the steps that are ARC's alone and `EmittedArcRuntime.lean` says what whole functions do. -/
import TrackedHeap.Steps
import EmittedArc
namespace EmittedArcHeap
open LlvmSubset LlvmSubset.Placed TrackedHeap

/-! ### Running the compiled functions in it -/

/-- `arc_let_go` or `arc_hold`, which call nothing. -/
def step (index : Nat) (args : List Val) : M Val :=
  match EmittedArc.module.funcs[index]? with
  | some ⟨entry :: rest⟩ => runBlocks noCalls 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- The count with one owner more. The largest count pins the block for good; a parked (0) or pinned one stays. -/
def oneMore (count : Int) : Int := if count = 2147483647 then -1 else if 0 < count then count + 1 else count

/-- The count with one owner less. A parked or pinned one stays. -/
def oneLess (count : Int) : Int := if 0 < count then count - 1 else count

/-- `arc_release_zero_locked`, on the body at `q`: a fault unless the caller may touch the heap and the block's count is 0. -/
def reclaim (q : Int) : M Val := do
  match ← loadAt (.int 32) (.int (q - 8)) with
  | .int 0 =>
    match ← loadAt (.int 64) (.ptr 6 0) with
    | .int before =>
      storeAt (.int 64) (.int (before + 1)) (.ptr 6 0)
      pure (.int 0)
    | _ => fault .badPointer
  | _ => fault .badArguments

/-- What the compiled functions call. `arc_let_go` and `arc_hold` run as compiled; the other four are stand-ins. -/
def runtime (far : Int) (p : Nat) : CallFn := fun index args =>
  if Nat.beq index EmittedArc.«arc_let_go» || Nat.beq index EmittedArc.«arc_hold» then step index args
  else match args with
    | [] =>
      if Nat.beq index EmittedArc.«heap_lock_shared» then turnLock .arc true
      else if Nat.beq index EmittedArc.«heap_unlock_shared» then turnLock .arc false
      else fault .noFunction
    | [.int q] =>
      if Nat.beq index EmittedArc.«arc_holds_far» then holdsFar far p q
      else if Nat.beq index EmittedArc.«arc_release_zero_locked» then reclaim q
      else fault .noFunction
    | _ => fault .noFunction

/-- Call compiled function `index` on `args`, where `arc_holds_far` answers `far` about the address `p`. -/
def call (far : Int) (p : Nat) (index : Nat) (args : List Val) : M Val :=
  match EmittedArc.module.funcs[index]? with
  | some ⟨entry :: rest⟩ => runBlocks (runtime far p) 4 ⟨entry :: rest⟩ 16 entry (entry.params.zip args)
  | _ => fault .noFunction

/-- That call in the heap `h`, by a caller that does not hold the lock. -/
def run (index : Nat) (args : List Val) (h : Heap) (p : Nat) (log : Trace) : Except Fault (Val × St) :=
  call h.far p index args (state .arc h p (alone h) log)

/-- What owners do with a block: there is a new one (`osp_retain`), or one lets go (`tracked_drop`). -/
inductive Call where
  | retain
  | drop

def Call.function : Call → Nat
  | .retain => EmittedArc.«osp_retain»
  | .drop => EmittedArc.«tracked_drop»

/-- The compiled functions, called in this order on the address `p`. -/
def calls (far : Int) (p : Nat) : List Call → M Unit
  | [] => pure ()
  | what :: rest => do let _ ← call far p what.function [.int p]; calls far p rest

/-! ### What the functions are for -/

/-- The heap once an owner let go of the block. -/
def dropped (h : Heap) : Heap :=
  { h with count := oneLess h.count, handed := if h.count = 1 then h.handed + 1 else h.handed }

/-- The heap once the block has one owner more. -/
def retained (h : Heap) : Heap := { h with count := oneMore h.count }

/-- The heap once the block has the layout `layout`: a string (kind 7, its lowest byte) also sets the mark that a
    string may hold an embedded NUL, unless it is set. -/
def laidOut (h : Heap) (layout : Int) : Heap :=
  { h with layout, mark := if bitsOf layout % 2 ^ 8 = 7 ∧ asSigned 8 h.mark = 0 then 1 else h.mark }

/-- What one call makes of a block. -/
def Call.leaves : Call → Heap → Heap
  | .retain => retained
  | .drop => dropped

/-- The heap after those calls on a block, one after another. -/
def after : List Call → Heap → Heap
  | [], h => h
  | what :: rest, h => after rest (what.leaves h)

/-- From so many owners, at least one: how many are left after those calls, and how often the last one let go. Then nothing counts any
    more. One owner more than the count can hold pins the block (-1), and then nothing counts either. -/
def owners (count : Int) : List Call → Int × Int
  | [] => (count, 0)
  | .retain :: rest => if count = 2147483647 then (-1, 0) else owners (count + 1) rest
  | .drop :: rest => if count = 1 then (0, 1) else owners (count - 1) rest

/-- What [GC-ARC-PERCEUS] asks of any calls on a block: the count is the number of owners left, and the block is handed to the reclaim when
    the last one lets go, once. A block that nobody owns, parked or pinned, stays as it is. -/
def lifetime (trace : List Call) (h : Heap) : Heap :=
  if 0 < h.count then { h with count := (owners h.count trace).1, handed := h.handed + (owners h.count trace).2 } else h

/-! ### ARC's own word, and `g_heap_mt` -/

section Memory
variable {h : Heap} {p : Nat} {mayTouch : Bool} {log : Trace}

theorem load_threads : loadAt (.int 32) (.int 131072) (state .arc h p mayTouch log) =
    .ok (.int h.threads, state .arc h p mayTouch (log.saw 1)) := by kernel_rfl
theorem load_nul : loadAt (.int 8) (.int 65536) (state .arc h p true log) = .ok (.int h.mark, state .arc h p true (log.saw 0)) := by kernel_rfl
theorem store_nul (v : Int) : storeAt (.int 8) (.int v) (.int 65536) (state .arc h p true log) =
    .ok ((), state .arc { h with mark := v } p true (log.saw 0)) := by kernel_rfl

end Memory
end EmittedArcHeap
