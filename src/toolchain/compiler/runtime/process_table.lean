/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [BUILTIN-PROCESS-RECYCLE]
The steps of the process table: which slot a handle lives in, which handle is
issued next, and when no handle is left to issue.

The runtime's build writes `process_table_gen.h` from this file: the table's
record and a claim, a place, a release and a lookup whole, with every read and
write of a slot ([MATH-CODE-CELLS]). `system_process_records.h` holds the table
as that record and changes it only by assigning what `afterClaim`, `afterPlace`
and `afterRelease` answer, so no order of claims, places and releases is left
to the C. `ProcessTableProofs.lean` states what every sequence of them keeps.

Not proved: the generator that writes the C (`osprey-lean`), the C compiler,
and that the table starts with the next number 1, nothing claimed and every
slot empty.
-/

namespace runtime.ProcessTable

/-- How many records the table holds. -/
def tableSlots : Int64 := 1000

/-- The slot of a handle: its remainder by the table's size. -/
def processSlot (wanted : Int64) : Int64 :=
  wanted - (wanted / tableSlots) * tableSlots

/-- No handle is left to issue: the next number would not be a handle, or the
    one after it would wrap. -/
def handlesSpent (next : Int64) : Bool :=
  next < 1 || next >= 9223372036854775807

/-- The number issued after `next`. -/
def handleAfter (next : Int64) : Int64 :=
  next + 1

/-- A slot is free when it holds no handle. -/
def slotFree (occupant : Int64) : Bool :=
  occupant == 0

/-- A handle is live only while its slot holds a record with its own number: a
    released handle stays dead even after a later handle reuses its slot. -/
def processHandleLive (occupant wanted : Int64) : Bool :=
  wanted >= 1 && occupant == wanted

/-- The slot that holds, or would hold, the handle `wanted`. A number that is
    no handle reads slot 0, where it is never found. -/
def tableSlotOf (wanted : Int64) : Int64 :=
  if wanted >= 1 then processSlot wanted else 0

/-- The slot one round of a claim looks at: that of the next number, or slot 0
    when no number is left. -/
def claimSlot (next : Int64) : Int64 :=
  if handlesSpent next then 0 else processSlot next

/-- The next number after one round of a claim: a round spends its number
    whether or not the slot was free. -/
def claimNext (next : Int64) : Int64 :=
  if handlesSpent next then next else handleAfter next

/-- What one round of a claim answers, given the handle in the slot it looked
    at: the handle it issues, `0` to try the next number, `-2` when none is left. -/
def claimAnswer (next occupant : Int64) : Int64 :=
  if handlesSpent next then -2 else if slotFree occupant then next else 0

/-- The handle that is claimed and waits to be placed after one round: the one
    just issued, or none. An earlier claim that was never placed is dropped. -/
def claimPending (next occupant : Int64) : Int64 :=
  let answer := claimAnswer next occupant
  if answer >= 1 then answer else 0

/-- Whether the claimed handle `pending` is stored in its slot: only a real
    handle, and only into a free slot. -/
def placed (pending occupant : Int64) : Bool :=
  pending >= 1 && slotFree occupant

/-- What the slot of `pending` holds after a place. -/
def placeOccupant (pending occupant : Int64) : Int64 :=
  if placed pending occupant then pending else occupant

/-- The claimed handle after a place: none, placed or not. -/
def placePending : Int64 := 0

/-- What the slot of `wanted` holds after a release of it: nothing if it held
    that very handle, and otherwise what it held. -/
def releaseOccupant (occupant wanted : Int64) : Int64 :=
  if processHandleLive occupant wanted then 0 else occupant

/-- The claimed handle after a release of `wanted`: a claim that is released
    before it is placed is gone. -/
def releasePending (pending wanted : Int64) : Int64 :=
  if pending == wanted then 0 else pending

/-- The table: the next handle number, the handle that is claimed and not yet
    placed (0 for none), and the handle each slot holds (0 for none). -/
structure Table where
  next : Int64
  pending : Int64
  holds : Int64 → Int64

/-- The slots with `value` in slot `slot`: what slot `other` then holds. -/
def stored (holds : Int64 → Int64) (slot value other : Int64) : Int64 :=
  if other == slot then value else holds other

/-- `process_at`: whether the handle `wanted` reaches a record. -/
def handleLive (table : Table) (wanted : Int64) : Bool :=
  processHandleLive (table.holds (tableSlotOf wanted)) wanted

/-- What one round of a claim answers. -/
def claimed (table : Table) : Int64 :=
  claimAnswer table.next (table.holds (claimSlot table.next))

/-- The table after one round of a claim. -/
def afterClaim (table : Table) : Table :=
  { table with next := claimNext table.next, pending := claimPending table.next (table.holds (claimSlot table.next)) }

/-- Whether a place stores the claimed handle. -/
def places (table : Table) : Bool :=
  placed table.pending (table.holds (tableSlotOf table.pending))

/-- The table after a place of whatever is claimed. -/
def afterPlace (table : Table) : Table :=
  { table with pending := placePending, holds := stored table.holds (tableSlotOf table.pending) (placeOccupant table.pending (table.holds (tableSlotOf table.pending))) }

/-- The table after a release of `wanted`, which may be any number at all. -/
def afterRelease (table : Table) (wanted : Int64) : Table :=
  { table with pending := releasePending table.pending wanted, holds := stored table.holds (tableSlotOf wanted) (releaseOccupant (table.holds (tableSlotOf wanted)) wanted) }

end runtime.ProcessTable
