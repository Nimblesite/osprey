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

def wants : List Int64 := [0, 1, 5, 1001, 1005, 234, 999, 1000, -1, 9223372036854775807]

/-- A table's two numbers and what five of its slots hold. -/
def shown (table : Table) : String :=
  s!"{num table.next} {num table.pending} {([0, 1, 5, 234, 999] : List Int64).map fun n => num (table.holds n)}"

def main : IO Unit := do
  for x in nums do
    IO.println s!"slot {num x} = {num (processSlot x)}"
    IO.println s!"spent {num x} = {bit (handlesSpent x)}"
    IO.println s!"after {num x} = {num (handleAfter x)}"
    IO.println s!"free {num x} = {bit (slotFree x)}"
    IO.println s!"slot-of {num x} = {num (tableSlotOf x)}"
    IO.println s!"claim-slot {num x} = {num (claimSlot x)}"
    IO.println s!"claim-next {num x} = {num (claimNext x)}"
    for y in nums do
      IO.println s!"live {num x} {num y} = {bit (processHandleLive x y)}"
      IO.println s!"claim-answer {num x} {num y} = {num (claimAnswer x y)}"
      IO.println s!"claim-pending {num x} {num y} = {num (claimPending x y)}"
      IO.println s!"placed {num x} {num y} = {bit (placed x y)}"
      IO.println s!"place-occupant {num x} {num y} = {num (placeOccupant x y)}"
      IO.println s!"release-occupant {num x} {num y} = {num (releaseOccupant x y)}"
      IO.println s!"release-pending {num x} {num y} = {num (releasePending x y)}"
  IO.println s!"place-pending = {num placePending}"
  for next in [1, 2, 1000, 1001, 123456789, 9223372036854775806, 9223372036854775807, 0, -5] do
    for pending in [0, 1, 5, 1001, 234, -3] do
      for (slot, held) in [((1 : Int64), (1 : Int64)), (1, 1001), (5, 5), (0, 1000), (999, 999)] do
        let table : Table := { next := next, pending := pending, holds := fun n => if n == slot then held else 0 }
        IO.println s!"claimed {shown table} = {num (claimed table)}"
        IO.println s!"after-claim {shown table} = {shown (afterClaim table)}"
        IO.println s!"places {shown table} = {bit (places table)}"
        IO.println s!"after-place {shown table} = {shown (afterPlace table)}"
        for wanted in wants do
          IO.println s!"handle-live {shown table} {num wanted} = {bit (handleLive table wanted)}"
          IO.println s!"after-release {shown table} {num wanted} = {shown (afterRelease table wanted)}"
