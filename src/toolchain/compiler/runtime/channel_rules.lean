/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [CONCURRENCY-CHANNEL]
The steps of a channel's buffer: which capacity it may have, whether a value
may go in or come out, which cell it goes to or comes from, and what the
buffer's three numbers are afterwards.

The runtime's build writes `channel_rules_gen.h` from this file, and
`fiber_channels.h` takes every step from it: `channel_put` and `channel_take`
load the buffer's numbers, hand them to the definitions below and store every
answer. A put with no room and a take with nothing buffered change nothing, so
no order of puts and takes is left to the C. `ChannelRulesProofs.lean` proves
that every sequence of them answers as a first-in, first-out queue does.

Not proved: the generator that writes the C (`osprey-lean`), the C compiler,
and that the C loads and stores the cells that the steps name.
-/

namespace runtime.ChannelRules

/-- The largest capacity: the buffer's numbers are C `int`s. -/
def capacityMax : Int64 := 2147483647

/-- Whether a channel of this capacity may be made. -/
def capacityOk (capacity : Int64) : Bool :=
  capacity >= 1 && capacity <= capacityMax

/-- The bytes of a buffer of `capacity` values. -/
def bufferBytes (capacity : Int64) : Int64 :=
  capacity * 8

/-- Whether a value may go in. -/
def hasRoom (count capacity : Int64) : Bool :=
  count < capacity

/-- Whether a value may come out. -/
def hasValue (count : Int64) : Bool :=
  count > 0

/-- The cell after `slot`, round the end of the buffer. -/
def slotAfter (slot capacity : Int64) : Int64 :=
  let next := slot + 1
  if next >= capacity then 0 else next

/-- Where the next value goes once a put is over. -/
def tailAfterPut (tail count capacity : Int64) : Int64 :=
  if hasRoom count capacity then slotAfter tail capacity else tail

/-- How many values are buffered once a put is over. -/
def countAfterPut (count capacity : Int64) : Int64 :=
  if hasRoom count capacity then count + 1 else count

/-- Where the next value comes from once a take is over. -/
def headAfterTake (head count capacity : Int64) : Int64 :=
  if hasValue count then slotAfter head capacity else head

/-- How many values are buffered once a take is over. -/
def countAfterTake (count : Int64) : Int64 :=
  if hasValue count then count - 1 else count

end runtime.ChannelRules
