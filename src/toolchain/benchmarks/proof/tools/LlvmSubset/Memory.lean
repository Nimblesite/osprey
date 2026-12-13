/- [IR-LEAN-MEMORY] The memory model. Memory is a list of allocations that
   only grows: a `Val.ptr block off` names allocation `block` for ever, so a
   freed allocation stays recognisable and any later use of it is a fault.

   Every change to memory is one of three primitives (`alloc`, `access`,
   `kill`), and each one is built from a step the ownership ledger accepts.
   Each primitive preserves `Good`. Ledger.lean composes these proofs for
   every successful interpreter run from a ledger-valid initial state. -/
import OwnershipLedger
import LlvmSubset.Syntax
namespace LlvmSubset
open OwnershipLedger (Action owned dead step)

/-- What the runtime keeps behind an allocation it manages itself. -/
inductive Obj where
  /-- Plain words, read and written by the emitted code. -/
  | raw
  /-- A persistent list: its elements, whether they are managed pointers, and
      whether a derived version has taken the elements over. -/
  | list (elems : List Val) (managed : Bool) (handedOver : Bool)
  /-- A list builder before `osprey_list_builder_seal` consumes it. -/
  | builder (elems : List Val) (managed : Bool)
  /-- A lent view into `source` starting at `skip` elements (owns no elements;
      depends on `source` remaining live). -/
  | listView (source : Nat) (skip : Nat)
  /-- A heap-allocated byte string (NUL-terminated in C, exact byte span here). -/
  | str (bytes : List Nat)
  deriving DecidableEq, Repr

structure Blk where
  live : Bool
  heap : Bool
  size : Nat
  layout : Nat
  cells : List (Nat × Val)
  obj : Obj
  rc : Nat := 1
  immortal : Bool := false
  widths : List (Nat × Nat) := []
  deriving DecidableEq, Repr

abbrev Mem := List Blk
abbrev Log := List (Nat × Action)

/-- The ledger's view: allocation `b`, while live, is owned by slot `b`. -/
def view (m : Mem) : OwnershipLedger.Heap := fun b =>
  match m[b]? with
  | some blk => if blk.live then owned b else dead
  | none => dead

/-- A ledger path that records the action taken at each step, newest first. -/
inductive Run : OwnershipLedger.Heap → Log → OwnershipLedger.Heap → Prop where
  | here (h) : Run h [] h
  | edge {start before log address action next} (preceding : Run start log before)
      (accepted : step (before address) action = some next) :
      Run start ((address, action) :: log)
        (fun atAddr => if atAddr = address then next else before atAddr)

theorem Run.path {start log finish} (run : Run start log finish) :
    OwnershipLedger.Path start finish := by
  induction run with
  | here => exact .here _
  | edge _ accepted ih => exact .edge ih accepted

theorem view_alloc (m : Mem) (blk : Blk) (alive : blk.live = true) :
    view (m ++ [blk]) =
      fun atAddr => if atAddr = m.length then owned m.length else view m atAddr := by
  funext a
  unfold view
  by_cases same : a = m.length
  · subst same; simp [alive]
  · by_cases inside : a < m.length
    · simp [same, List.getElem?_append_left inside]
    · have past : m.length ≤ a := Nat.le_of_not_lt inside
      have beyond : m.length < a := Nat.lt_of_le_of_ne past (Ne.symm same)
      have none₁ : (m ++ [blk])[a]? = none := by
        apply List.getElem?_eq_none
        simp only [List.length_append, List.length_singleton]
        exact Nat.succ_le_of_lt beyond
      have none₂ : m[a]? = none := List.getElem?_eq_none past
      simp [same, none₁, none₂]

theorem view_set (m : Mem) (b : Nat) (old next : Blk) (found : m[b]? = some old) :
    view (m.set b next) =
      fun atAddr => if atAddr = b then (if next.live then owned b else dead)
        else view m atAddr := by
  funext a
  unfold view
  have inside : b < m.length := by
    rcases Nat.lt_or_ge b m.length with h | h
    · exact h
    · rw [List.getElem?_eq_none h] at found; cases found
  by_cases same : a = b
  · subst same; simp [List.getElem?_set_self inside]
  · simp [same, List.getElem?_set_ne (Ne.symm same)]

/-- The interpreter's state: memory, ledger log, active ownership-frame stack
    (newest first), lazy immortal empty-list singleton index, and constant rodata
    byte strings keyed by their module global address. -/
structure St where
  mem : Mem
  log : Log
  frames : List (Nat × Option Nat) := []
  emptyList : Option Nat := none
  rodata : List (Int × List Nat) := []

/-- A state reached only through steps the ownership ledger accepts. -/
def Good (s : St) : Prop := Run (fun _ => dead) s.log (view s.mem)

/-- A computation over the state that may fault. Memory changes only through
    the four primitives below, so what holds of them holds of every run. -/
def M (α : Type) := St → Except Fault (α × St)

instance : Monad M where
  pure a := fun s => .ok (a, s)
  bind m f := fun s =>
    match m s with
    | .ok (a, next) => f a next
    | .error e => .error e

def fault {α : Type} (e : Fault) : M α := fun _ => .error e

instance : MonadLift (Except Fault) M where
  monadLift
    | .ok a => pure a
    | .error e => fault e

def St.allocated (s : St) (heap : Bool) (size layout : Nat) (cells : List (Nat × Val)) (obj : Obj)
    (immortal : Bool := false) : St :=
  { s with
    mem := s.mem ++ [⟨true, heap, size, layout, cells, obj, 1, immortal, []⟩]
    log := (s.mem.length, .alloc s.mem.length) :: s.log }

/-- A fresh allocation: the ledger's `alloc` on a cell that never existed. -/
def allocBlk (heap : Bool) (size layout : Nat) (cells : List (Nat × Val)) (obj : Obj) : M Nat :=
  fun s => .ok (s.mem.length, s.allocated heap size layout cells obj)

/-- The immortal `osprey_list_empty()` singleton: allocated once, reused on
    every subsequent call, never freed and excluded from live heap counts. -/
def emptyListSingleton : M Nat := fun s =>
  match s.emptyList with
  | some b => .ok (b, s)
  | none =>
    let b := s.mem.length
    let next := s.allocated false 56 0 [(0, .int 0)] (.list [] false false) true
    .ok (b, { next with emptyList := some b })

/-- Equality on `Option Nat` via `Nat.beq` (no `DecidableEq` proof terms). -/
def optNatEq : Option Nat → Option Nat → Bool
  | none, none => true
  | some a, some b => Nat.beq a b
  | _, _ => false

/-- Membership of frame `x` in the active frame stack via `Nat.beq`. -/
def framesContains (x : Nat) : List (Nat × Option Nat) → Bool
  | [] => false
  | (h, _) :: t => if Nat.beq h x then true else framesContains x t

/-- Equality on active frame stacks via `Nat.beq`. -/
def framesEq : List (Nat × Option Nat) → List (Nat × Option Nat) → Bool
  | [], [] => true
  | (a, sa) :: ar, (b, sb) :: br =>
    if Nat.beq a b && optNatEq sa sb then framesEq ar br else false
  | _, _ => false

/-- Push a live ownership frame and its optional slots buffer onto the LIFO stack,
    rejecting duplicate pushes of an already-active frame. -/
def pushOwnerFrame (frame : Nat) (slots : Option Nat) : M Unit := fun s =>
  if framesContains frame s.frames then .error .doubleFree
  else .ok ((), { s with frames := (frame, slots) :: s.frames })

/-- Pop the innermost ownership frame, requiring exact LIFO match, and return its slots buffer. -/
def popOwnerFrame (frame : Nat) : M (Option Nat) := fun s =>
  match s.frames with
  | (top, slots) :: rest =>
    if Nat.beq top frame then .ok (slots, { s with frames := rest })
    else .error .useAfterFree
  | [] => .error .useAfterFree

/-- Snapshot the current active ownership-frame stack. -/
def currentFrames : M (List (Nat × Option Nat)) := fun s => .ok (s.frames, s)

/-- Verify that the returning function popped every ownership frame it pushed. -/
def requireFrames (expected : List (Nat × Option Nat)) : M Unit := fun s =>
  if framesEq s.frames expected then .ok ((), s) else .error .useAfterFree

/-- Direct structural block lookup (avoids `GetElem?` typeclass reduction in
    Osprey's proof kernel, [IR-LEAN-FORCE]). -/
def getBlk : Mem → Nat → Option Blk
  | [], _ => none
  | h :: _, 0 => some h
  | _ :: t, n + 1 => getBlk t n

theorem getBlk_eq (m : Mem) (b : Nat) : getBlk m b = m[b]? := by
  induction m generalizing b with
  | nil => cases b <;> rfl
  | cons h t ih => cases b with
    | zero => rfl
    | succ n => exact ih n

/-- Direct structural block update. -/
def setBlk : Mem → Nat → Blk → Mem
  | [], _, _ => []
  | _ :: t, 0, x => x :: t
  | h :: t, n + 1, x => h :: setBlk t n x

theorem setBlk_eq (m : Mem) (b : Nat) (x : Blk) : setBlk m b x = m.set b x := by
  induction m generalizing b with
  | nil => cases b <;> rfl
  | cons h t ih => cases b with
    | zero => rfl
    | succ n => simp [setBlk, List.set, ih n]

/-- The live allocation `b`; `dead` is the fault using a freed one is. -/
def liveBlk (dead : Fault) (b : Nat) : M Blk := fun s =>
  match getBlk s.mem b with
  | none => .error .badPointer
  | some blk => if blk.live then .ok (blk, s) else .error dead

/-- Read the immutable rodata table carried by the state. -/
def currentRodata : M (List (Int × List Nat)) := fun s => .ok (s.rodata, s)

/-- Read the current memory snapshot without mutating the ledger. -/
def currentMem : M Mem := fun s => .ok (s.mem, s)

/-- Read or write through a live allocation: the ledger's `read` by its owner. -/
def touch (b : Nat) (cells : List (Nat × Val)) (obj : Obj) : M Unit :=
  fun ⟨mem, log, frames, emptyList, rodata⟩ =>
    match getBlk mem b with
    | none => .error .badPointer
    | some ⟨live, heap, size, layout, _, _, rc, immortal, widths⟩ =>
      if live then
        .ok ((), ⟨setBlk mem b ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩,
          (b, .read b) :: log, frames, emptyList, rodata⟩)
      else .error .useAfterFree

/-- Write cells and their byte widths through a live allocation. -/
def touchWithWidths (b : Nat) (cells : List (Nat × Val)) (widths : List (Nat × Nat))
    (obj : Obj) : M Unit :=
  fun ⟨mem, log, frames, emptyList, rodata⟩ =>
    match getBlk mem b with
    | none => .error .badPointer
    | some ⟨live, heap, size, layout, _, _, rc, immortal, _⟩ =>
      if live then
        .ok ((), ⟨setBlk mem b ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩,
          (b, .read b) :: log, frames, emptyList, rodata⟩)
      else .error .useAfterFree

/-- Update the ARC reference count of a live allocation: records a ledger read. -/
def setRc (b : Nat) (rc : Nat) : M Unit :=
  fun ⟨mem, log, frames, emptyList, rodata⟩ =>
    match getBlk mem b with
    | none => .error .badPointer
    | some ⟨live, heap, size, layout, cells, obj, _, immortal, widths⟩ =>
      if live then
        .ok ((), ⟨setBlk mem b ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩,
          (b, .read b) :: log, frames, emptyList, rodata⟩)
      else .error .useAfterFree

/-- Free a live allocation: the ledger's `free` by its owner. -/
def killBlk (b : Nat) : M Unit :=
  fun ⟨mem, log, frames, emptyList, rodata⟩ =>
    match getBlk mem b with
    | none => .error .badPointer
    | some ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩ =>
      if live then
        .ok ((), ⟨setBlk mem b ⟨false, heap, size, layout, cells, obj, rc, immortal, widths⟩,
          (b, .free b) :: log, frames, emptyList, rodata⟩)
      else .error .doubleFree

/-- Whatever `m` answers, it answers from a good state with a good state. -/
def Preserves {α : Type} (m : M α) : Prop :=
  ∀ s a next, m s = .ok (a, next) → Good s → Good next

theorem Preserves.pure {α : Type} (a : α) : Preserves (Pure.pure a : M α) := by
  intro s b next h good
  cases h
  exact good

theorem Preserves.fault {α : Type} (e : Fault) : Preserves (fault e : M α) := by
  intro s b next h
  cases h

theorem Preserves.bind {α β : Type} {m : M α} {f : α → M β}
    (first : Preserves m) (rest : ∀ a, Preserves (f a)) : Preserves (m >>= f) := by
  intro s b next h good
  show Good next
  have h' : (match m s with
      | .ok (a, mid) => f a mid
      | .error e => .error e) = .ok (b, next) := h
  split at h'
  · rename_i a mid found
    exact rest a mid b next h' (first s a mid found good)
  · cases h'

theorem Preserves.lift {α : Type} (e : Except Fault α) : Preserves (liftM e : M α) := by
  cases e with
  | ok a => exact Preserves.pure a
  | error e => exact Preserves.fault e

theorem allocBlk_preserves (heap : Bool) (size layout : Nat) (cells : List (Nat × Val))
    (obj : Obj) : Preserves (allocBlk heap size layout cells obj) := by
  intro s a next h good
  cases h
  show Run _ _ (view (s.mem ++ [_]))
  rw [view_alloc s.mem _ rfl]
  refine .edge good ?_
  have fresh : view s.mem s.mem.length = dead := by simp [view]
  simp [fresh, step]

theorem emptyListSingleton_preserves : Preserves emptyListSingleton := by
  intro s a next h good
  unfold emptyListSingleton at h
  cases hEmpty : s.emptyList with
  | some b =>
    rw [hEmpty] at h
    cases h
    exact good
  | none =>
    rw [hEmpty] at h
    cases h
    show Run _ _ (view (s.mem ++ [_]))
    rw [view_alloc s.mem _ rfl]
    refine .edge good ?_
    have fresh : view s.mem s.mem.length = dead := by simp [view]
    simp [fresh, step]

theorem pushOwnerFrame_preserves (frame : Nat) (slots : Option Nat) :
    Preserves (pushOwnerFrame frame slots) := by
  intro s a next h good
  unfold pushOwnerFrame at h
  split at h
  · cases h
  · cases h; exact good

theorem popOwnerFrame_preserves (frame : Nat) : Preserves (popOwnerFrame frame) := by
  intro s a next h good
  unfold popOwnerFrame at h
  cases hFrames : s.frames with
  | nil => rw [hFrames] at h; cases h
  | cons entry rest =>
    rcases entry with ⟨top, slots⟩
    rw [hFrames] at h
    dsimp only at h
    cases hEq : Nat.beq top frame with
    | true => rw [hEq] at h; simp at h; rcases h with ⟨_, rfl⟩; exact good
    | false => rw [hEq] at h; simp at h

theorem currentFrames_preserves : Preserves currentFrames := by
  intro s a next h good
  cases h; exact good

theorem requireFrames_preserves (expected : List (Nat × Option Nat)) :
    Preserves (requireFrames expected) := by
  intro s a next h good
  unfold requireFrames at h
  split at h
  · cases h; exact good
  · cases h

theorem liveBlk_preserves (dead : Fault) (b : Nat) : Preserves (liveBlk dead b) := by
  intro s a next h good
  unfold liveBlk at h
  rw [getBlk_eq] at h
  split at h
  · cases h
  · split at h
    · cases h; exact good
    · cases h

theorem currentRodata_preserves : Preserves currentRodata := by
  intro s a next h good
  cases h; exact good

theorem currentMem_preserves : Preserves currentMem := by
  intro s a next h good
  cases h; exact good

theorem touch_preserves (b : Nat) (cells : List (Nat × Val)) (obj : Obj) :
    Preserves (touch b cells obj) := by
  intro ⟨mem, log, frames, emptyList, rodata⟩ a next h good
  unfold touch at h; dsimp only at h
  rw [getBlk_eq] at h
  split at h
  · cases h
  · rename_i live heap size layout c0 o0 rc immortal w0 found
    split at h
    · rename_i alive
      cases h
      show Run _ _ (view (setBlk mem b _))
      rw [setBlk_eq, view_set mem b ⟨live, heap, size, layout, c0, o0, rc, immortal, w0⟩ _ found]
      have before : view mem b = owned b := by simp [view, found, alive]
      have accepted : step (view mem b) (.read b) = some (owned b) := by
        simp [before, step, owned]
      simpa [alive] using Run.edge good accepted
    · cases h

theorem touchWithWidths_preserves (b : Nat) (cells : List (Nat × Val)) (widths : List (Nat × Nat))
    (obj : Obj) : Preserves (touchWithWidths b cells widths obj) := by
  intro ⟨mem, log, frames, emptyList, rodata⟩ a next h good
  unfold touchWithWidths at h; dsimp only at h
  rw [getBlk_eq] at h
  split at h
  · cases h
  · rename_i live heap size layout c0 o0 rc immortal w0 found
    split at h
    · rename_i alive
      cases h
      show Run _ _ (view (setBlk mem b _))
      rw [setBlk_eq, view_set mem b ⟨live, heap, size, layout, c0, o0, rc, immortal, w0⟩ _ found]
      have before : view mem b = owned b := by simp [view, found, alive]
      have accepted : step (view mem b) (.read b) = some (owned b) := by
        simp [before, step, owned]
      simpa [alive] using Run.edge good accepted
    · cases h

theorem setRc_preserves (b : Nat) (rc : Nat) : Preserves (setRc b rc) := by
  intro ⟨mem, log, frames, emptyList, rodata⟩ a next h good
  unfold setRc at h; dsimp only at h
  rw [getBlk_eq] at h
  split at h
  · cases h
  · rename_i live heap size layout cells obj rc0 immortal widths found
    split at h
    · rename_i alive
      cases h
      show Run _ _ (view (setBlk mem b _))
      rw [setBlk_eq, view_set mem b ⟨live, heap, size, layout, cells, obj, rc0, immortal, widths⟩ _ found]
      have before : view mem b = owned b := by simp [view, found, alive]
      have accepted : step (view mem b) (.read b) = some (owned b) := by
        simp [before, step, owned]
      simpa [alive] using Run.edge good accepted
    · cases h

theorem killBlk_preserves (b : Nat) : Preserves (killBlk b) := by
  intro ⟨mem, log, frames, emptyList, rodata⟩ a next h good
  unfold killBlk at h; dsimp only at h
  rw [getBlk_eq] at h
  split at h
  · cases h
  · rename_i live heap size layout cells obj rc immortal widths found
    split at h
    · rename_i alive
      cases h
      show Run _ _ (view (setBlk mem b _))
      rw [setBlk_eq, view_set mem b ⟨live, heap, size, layout, cells, obj, rc, immortal, widths⟩ _ found]
      have before : view mem b = owned b := by simp [view, found, alive]
      have accepted : step (view mem b) (.free b) = some dead := by
        simp [before, step, owned, dead]
      simpa using Run.edge good accepted
    · cases h

/-- Memory before anything is allocated. -/
def St.empty : St := ⟨[], [], [], none, []⟩

/-- Memory before anything is allocated, loaded with constant module rodata. -/
def St.withRodata (ro : List (Int × List Nat)) : St := ⟨[], [], [], none, ro⟩

theorem St.empty_good : Good St.empty := .here _

theorem St.withRodata_good (ro : List (Int × List Nat)) : Good (St.withRodata ro) := .here _

/-- A good state is a ledger path from the empty heap, so every allocation in
    it is in a valid ledger state: live with exactly one owner, or dead. -/
theorem Good.safe {s : St} (good : Good s) : OwnershipLedger.Safe (view s.mem) :=
  OwnershipLedger.from_empty good.path

end LlvmSubset
