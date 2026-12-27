import process_table
/-! [MATH-CODE-C] What Lean itself computes for every step of the process table, on every
combination of the boundary values below. `rules-agree.sh` prints the same table from the
generated C and the two have to be the same text. -/
open runtime.ProcessTable

def nums : List Int64 := [-9223372036854775808, -9223372036854775807, -1001, -1000, -999, -1, 0, 1, 2,
  999, 1000, 1001, 1999, 2000, 2001, 123456789, 9223372036854775000, 9223372036854775806,
  9223372036854775807]

def bit (b : Bool) : String := if b then "1" else "0"
def num (n : Int64) : String := toString n.toInt

def main : IO Unit := do
  for x in nums do
    IO.println s!"slot {num x} = {num (processSlot x)}"
    IO.println s!"spent {num x} = {bit (handlesSpent x)}"
    IO.println s!"after {num x} = {num (handleAfter x)}"
    IO.println s!"free {num x} = {bit (slotFree x)}"
    for y in nums do
      IO.println s!"live {num x} {num y} = {bit (processHandleLive x y)}"
