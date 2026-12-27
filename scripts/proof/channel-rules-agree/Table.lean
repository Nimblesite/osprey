import channel_rules
/-! [MATH-CODE-C] What Lean itself computes for every step of a channel's buffer, on every
combination of the boundary values below. `rules-agree.sh` prints the same table from the
generated C and the two have to be the same text. -/
open runtime.ChannelRules

def nums : List Int64 := [-9223372036854775808, -9223372036854775807, -2147483648, -2, -1, 0, 1, 2, 3,
  7, 8, 2147483646, 2147483647, 2147483648, 1152921504606846975, 1152921504606846976,
  9223372036854775806, 9223372036854775807]

def bit (b : Bool) : String := if b then "1" else "0"
def num (n : Int64) : String := toString n.toInt

/-- A buffer over cells that hold `10 * n + 7` in cell `n`. -/
def buffer (capacity head tail count : Int64) : Buffer :=
  { capacity := capacity, head := head, tail := tail, count := count, cells := fun n => 10 * n + 7 }

def shown (b : Buffer) : String :=
  let cells := (List.range b.capacity.toInt.toNat).map fun n => num (b.cells (Int64.ofNat n))
  s!"{num b.capacity} {num b.head} {num b.tail} {num b.count} {cells}"

def main : IO Unit := do
  IO.println s!"capacity-max = {num capacityMax}"
  for x in nums do
    IO.println s!"capacity-ok {num x} = {bit (capacityOk x)}"
    IO.println s!"bytes {num x} = {num (bufferBytes x)}"
    IO.println s!"has-value {num x} = {bit (hasValue x)}"
    for y in nums do
      IO.println s!"has-room {num x} {num y} = {bit (hasRoom x y)}"
      IO.println s!"slot-after {num x} {num y} = {num (slotAfter x y)}"
  for slot in List.range 5 do
    for other in List.range 5 do
      for x in nums do
        let slot := Int64.ofNat slot
        let other := Int64.ofNat other
        IO.println s!"stored {num slot} {num x} {num other} = {num (stored (fun n => 10 * n + 7) slot x other)}"
  for size in [1, 2, 3, 5] do
    let capacity := Int64.ofNat size
    IO.println s!"fresh {size} = {shown (fresh capacity fun n => 10 * n + 7)}"
    for head in List.range size do
      for tail in List.range size do
        for count in List.range (size + 1) do
          let b := buffer capacity (Int64.ofNat head) (Int64.ofNat tail) (Int64.ofNat count)
          IO.println s!"accepts {shown b} = {bit (accepts b)}"
          IO.println s!"non-empty {shown b} = {bit (nonEmpty b)}"
          IO.println s!"front {shown b} = {num (front b)}"
          IO.println s!"put {shown b} = {shown (put b 99)}"
          IO.println s!"take {shown b} = {shown (take b)}"
