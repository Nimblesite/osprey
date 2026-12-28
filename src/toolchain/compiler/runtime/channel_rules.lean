/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [CONCURRENCY-CHANNEL]
The steps of a channel's buffer: which capacity it may have, whether a value
may go in or come out, which cell it goes to or comes from, and what the
buffer's three numbers are afterwards.

The runtime's build writes `channel_rules_gen.h` from this file: the buffer's
record, the new buffer, and `put`, `take` and `front` whole, with the read and
the write of the cell ([MATH-CODE-CELLS]). `fiber_channels.h` holds a channel's
buffer as that record and changes it only by assigning what `put` and `take`
answer. A put with no room and a take with nothing buffered change nothing, so
no order of puts and takes is left to the C. `ChannelRulesProofs.lean` proves
that every sequence of them answers as a first-in, first-out queue does.

Not proved: the generator that writes the C (`osprey-lean`), the C compiler,
and that the cells a channel is made over are `capacity` words of memory.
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

/-- A channel's buffer: its capacity, the cell the next value comes from, the
    cell the next value goes to, how many values it holds, and its cells. -/
structure Buffer where
  capacity : Int64
  head : Int64
  tail : Int64
  count : Int64
  cells : Int64 → Int64

/-- The cells with `value` in cell `slot`: what cell `other` then holds. -/
def stored (cells : Int64 → Int64) (slot value other : Int64) : Int64 :=
  if other == slot then value else cells other

/-- The buffer of a channel that was just made, over the cells it was given. -/
def fresh (capacity : Int64) (cells : Int64 → Int64) : Buffer :=
  { capacity := capacity, head := 0, tail := 0, count := 0, cells := cells }

/-- Whether a put stores its value. -/
def accepts (buffer : Buffer) : Bool :=
  hasRoom buffer.count buffer.capacity

/-- Whether a take gets a value. -/
def nonEmpty (buffer : Buffer) : Bool :=
  hasValue buffer.count

/-- The value a take gets: the one that has waited longest. -/
def front (buffer : Buffer) : Int64 :=
  buffer.cells buffer.head

/-- The buffer once `value` was put: at the back when there is room, and
    otherwise nothing changes. -/
def put (buffer : Buffer) (value : Int64) : Buffer :=
  if accepts buffer then
    { buffer with tail := slotAfter buffer.tail buffer.capacity, count := buffer.count + 1, cells := stored buffer.cells buffer.tail value }
  else buffer

/-- The buffer once a value was taken: the front is gone when there was one,
    and otherwise nothing changes. -/
def take (buffer : Buffer) : Buffer :=
  if nonEmpty buffer then
    { buffer with head := slotAfter buffer.head buffer.capacity, count := buffer.count - 1 }
  else buffer

end runtime.ChannelRules
