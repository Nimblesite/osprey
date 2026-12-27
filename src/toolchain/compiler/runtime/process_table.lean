/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [BUILTIN-PROCESS-RECYCLE]
The steps of the process table: which slot a handle lives in, which handle is
issued next, and when no handle is left to issue.

The runtime's build writes `process_table_gen.h` from this file, and
`system_process_records.h` takes every step from it. The table is three things:
the next number, the handle that was claimed and is not yet placed, and the
handle each slot holds. A claim, a place and a release each load some of them,
hand them to the definitions below and store every answer: which cell to load,
what to store in it and what to answer are all decided here, so no order of
claims, places and releases is left to the C. `ProcessTableProofs.lean` proves
what every sequence of them keeps.

Not proved: the generator that writes the C (`osprey-lean`), the C compiler,
and that the C loads and stores the cells that the steps name.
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

end runtime.ProcessTable
