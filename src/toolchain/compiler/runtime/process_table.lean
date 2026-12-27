/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [BUILTIN-PROCESS-RECYCLE]
The steps of the process table: which slot a handle lives in, which handle is
issued next, and when no handle is left to issue.

The runtime's build writes `process_table_gen.h` from this file, and
`system_process_records.h` takes every step from it: it only loads the table,
calls a step and stores the answer. `ProcessTableProofs.lean` proves what every
sequence of those steps keeps.

Not proved: the generator that writes the C (`osprey-lean`), the C compiler,
and that the C loads and stores what the steps are given and answer.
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

end runtime.ProcessTable
