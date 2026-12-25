/- [MEM-OWNERSHIP-STATIC-MODEL] One allocation as the ledger sees it, and the
   only steps it accepts. `LlvmSubset` logs an action at each allocation, read,
   write and free of the compiled code it runs, and
   `LlvmSubset.run_follows_ledger` proves every such log is a `Path` here. The
   borrows and moves the compiler plans never reach its output, so no theorem
   in this file is about them. -/
namespace OwnershipLedger

abbrev Slot := Nat

structure Cell where
  live : Bool
  owners : List Slot
  deriving DecidableEq

def dead : Cell := ⟨false, []⟩
def owned (owner : Slot) : Cell := ⟨true, [owner]⟩

/-- A live allocation has exactly one owner and a freed one has none. -/
def Valid (c : Cell) : Prop :=
  if c.live then ∃ owner, c.owners = [owner] else c.owners = []

/-- What compiled code does to an allocation. A write is logged as a read. -/
inductive Action where
  | alloc (owner : Slot)
  | read (slot : Slot)
  | free (owner : Slot)

/-- One accepted step; `none` is a fault. -/
def step (c : Cell) : Action → Option Cell
  | .alloc owner => if c = dead then some (owned owner) else none
  | .read slot => if c.live && c.owners.contains slot then some c else none
  | .free owner => if c = owned owner then some { c with live := false, owners := [] } else none

theorem step_preserves {c next : Cell} {a : Action}
    (valid : Valid c) (accepted : step c a = some next) : Valid next := by
  cases a <;> simp only [step] at accepted <;> split at accepted <;> cases accepted
  · simp [Valid, owned]
  · exact valid
  · simp [Valid]

abbrev Heap := Nat → Cell
def Safe (h : Heap) : Prop := ∀ address, Valid (h address)

/-- Accepted steps on single cells of a heap, in any order. -/
inductive Path : Heap → Heap → Prop where
  | here (h) : Path h h
  | edge {start before address action next} (preceding : Path start before)
      (accepted : step (before address) action = some next) :
      Path start (fun atAddr => if atAddr = address then next else before atAddr)

theorem path_preserves {start finish} (path : Path start finish)
    (initial : Safe start) : Safe finish := by
  induction path with
  | here => exact initial
  | @edge before address action next _ accepted ih =>
    intro atAddr
    by_cases same : atAddr = address
    · simpa [same] using step_preserves (ih address) accepted
    · simpa [same] using ih atAddr

theorem from_empty {finish} (path : Path (fun _ => dead) finish) : Safe finish :=
  path_preserves path (fun _ => by simp [Valid, dead])

/-- Nothing but a fresh allocation is accepted on a freed cell: no read after a
    free and no second free. -/
theorem dead_rejects {a : Action} {next : Cell} (accepted : step dead a = some next) :
    ∃ owner, a = .alloc owner := by
  cases a with
  | alloc owner => exact ⟨owner, rfl⟩
  | read _ | free _ => simp [step, dead, owned] at accepted

/-- Every death is one free, by the owner. -/
theorem only_free_kills {c next : Cell} {a : Action} (alive : c.live = true)
    (accepted : step c a = some next) (ended : next.live = false) :
    ∃ owner, a = .free owner ∧ c = owned owner := by
  cases a with
  | free owner =>
    simp only [step] at accepted
    split at accepted
    · rename_i shape
      exact ⟨owner, rfl, shape⟩
    · contradiction
  | alloc owner =>
    simp only [step] at accepted
    split at accepted <;> cases accepted
    simp [owned] at ended
  | read _ =>
    simp only [step] at accepted
    split at accepted <;> cases accepted
    simp [alive] at ended

/-- A read is accepted only on a live allocation. -/
theorem read_needs_live {c next : Cell} {slot : Slot}
    (accepted : step c (.read slot) = some next) : c.live = true := by
  simp only [step] at accepted
  split at accepted
  · rename_i guard
    simp only [Bool.and_eq_true] at guard
    exact guard.1
  · contradiction

end OwnershipLedger
