import arc_count
/-! [MATH-CODE-C] What Lean itself computes for every rule about a block's count.
`rules-agree.sh` prints the same table from the generated C and the two have to be the
same text. -/
open runtime.ArcCount

def nums : List Int64 := [-9223372036854775808, -2147483648, -2, -1, 0, 1, 2, 3, 2147483645, 2147483646, 2147483647,
  2147483648, 4294967295, 4294967296, 9223372036854775806, 9223372036854775807]

def num (n : Int64) : String := toString n.toInt
def bit (b : Bool) : String := if b then "1" else "0"

def main : IO Unit := do
  for x in nums do
    IO.println s!"counted {num x} = {bit (counted x)}"
    IO.println s!"dup {num x} = {num (dup x)}"
    IO.println s!"drop {num x} = {num (drop x)}"
    IO.println s!"frees {num x} = {bit (frees x)}"
