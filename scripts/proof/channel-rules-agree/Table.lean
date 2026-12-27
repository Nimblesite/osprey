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

def main : IO Unit := do
  IO.println s!"capacity-max = {num capacityMax}"
  for x in nums do
    IO.println s!"capacity-ok {num x} = {bit (capacityOk x)}"
    IO.println s!"bytes {num x} = {num (bufferBytes x)}"
    IO.println s!"has-value {num x} = {bit (hasValue x)}"
    IO.println s!"count-after-take {num x} = {num (countAfterTake x)}"
    for y in nums do
      IO.println s!"has-room {num x} {num y} = {bit (hasRoom x y)}"
      IO.println s!"slot-after {num x} {num y} = {num (slotAfter x y)}"
      IO.println s!"count-after-put {num x} {num y} = {num (countAfterPut x y)}"
      for z in nums do
        IO.println s!"tail-after-put {num x} {num y} {num z} = {num (tailAfterPut x y z)}"
        IO.println s!"head-after-take {num x} {num y} {num z} = {num (headAfterTake x y z)}"
