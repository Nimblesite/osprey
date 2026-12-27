/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-MEMORY] One allocation as the ledger sees it, and the only steps it
   accepts. `LlvmSubset` logs an action at each allocation, read, write and
   free of the compiled code it runs, the runtime calls included, and
   `LlvmSubset.run_follows_ledger` proves every such log is a `Run` here.

   A slot is the allocation's own number. The borrows and moves the compiler
   plans never reach its output, so nothing here is about them. -/
namespace OwnershipLedger

abbrev Slot := Nat

structure Cell where
  live : Bool
  owners : List Slot
  deriving DecidableEq

def dead : Cell := ⟨false, []⟩
def owned (owner : Slot) : Cell := ⟨true, [owner]⟩

/-- What compiled code does to an allocation. A write is logged as a read. -/
inductive Action where
  | alloc (owner : Slot)
  | read (slot : Slot)
  | free (owner : Slot)

/-- One accepted step; `none` is a fault: a read or free of a freed allocation. -/
def step (c : Cell) : Action → Option Cell
  | .alloc owner => if c = dead then some (owned owner) else none
  | .read slot => if c.live && c.owners.contains slot then some c else none
  | .free owner => if c = owned owner then some { c with live := false, owners := [] } else none

abbrev Heap := Nat → Cell
abbrev Log := List (Nat × Action)

/-- Accepted steps on single allocations, in any order, with the action taken at each, newest first. -/
inductive Run : Heap → Log → Heap → Prop where
  | here (h) : Run h [] h
  | edge {start before log address action next} (preceding : Run start log before)
      (accepted : step (before address) action = some next) :
      Run start ((address, action) :: log)
        (fun atAddr => if atAddr = address then next else before atAddr)

/-- The ledger accepts no read and no free of a freed allocation, only its number for a fresh one. -/
theorem dead_refuses {action : Action} {next : Cell} (accepted : step dead action = some next) :
    ∃ owner, action = .alloc owner := by
  cases action with
  | alloc owner => exact ⟨owner, rfl⟩
  | read _ | free _ => simp [step, dead, owned] at accepted

/-- What a log of accepted steps rules out: once allocation `b` was freed, and until its number is given
    out again, nothing reads, writes or frees it. -/
theorem nothing_after_free {start : Heap} {earlier : Log} {b owner : Nat} :
    ∀ {later : Log} {finish}, Run start (later ++ (b, .free owner) :: earlier) finish →
      (∀ fresh, (b, .alloc fresh) ∉ later) → finish b = dead ∧ ∀ action, (b, action) ∉ later
  | [], _, .edge _ accepted, _ => by
    refine ⟨?_, fun _ => List.not_mem_nil⟩
    simp only [step] at accepted
    split at accepted <;> cases accepted
    simp [dead]
  | (_, _) :: _, _, .edge preceding accepted, kept => by
    obtain ⟨gone, unused⟩ := nothing_after_free preceding fun fresh found => kept fresh (.tail _ found)
    rename_i address action later before next
    by_cases same : address = b
    · subst same
      rw [gone] at accepted
      obtain ⟨fresh, isAlloc⟩ := dead_refuses accepted
      exact absurd (isAlloc ▸ .head _) (kept fresh)
    · refine ⟨by simp [Ne.symm same, gone], fun a found => ?_⟩
      cases found with
      | head => exact same rfl
      | tail _ found => exact unused a found

/-- Newest action first: nothing reads, writes or frees an allocation after it was freed, until its number is
    given out again. This speaks of the log alone, so reading it takes none of the rules above. -/
def Clean (log : Log) : Prop :=
  ∀ later b owner earlier, log = later ++ (b, .free owner) :: earlier →
    (∀ fresh, (b, .alloc fresh) ∉ later) → ∀ action, (b, action) ∉ later

theorem Run.clean {start finish : Heap} {log : Log} (run : Run start log finish) : Clean log :=
  fun _ _ _ _ split kept => (nothing_after_free (split ▸ run) kept).2

end OwnershipLedger
