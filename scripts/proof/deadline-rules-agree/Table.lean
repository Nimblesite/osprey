import deadline_rules
/-! [MATH-CODE-C] What Lean itself computes for every deadline rule, on every combination of
the values below. `rules-agree.sh` prints the same table from the generated C and the two
have to be the same text. -/
open runtime.DeadlineRules

def bools : List Bool := [false, true]
def nums : List Int64 := [-9223372036854775808, -1, 0, 1, 2, 2147483647, 4294967296, 9223372036854775807]

def bit (b : Bool) : String := if b then "1" else "0"
def num (n : Int64) : String := toString n.toInt

def main : IO Unit := do
  for n in nums do
    IO.println s!"enter {num n} = {num (shieldsAfterEnter n)}"
    IO.println s!"leave {num n} = {num (shieldsAfterLeave n)}"
    for a in bools do for b in bools do
      IO.println s!"can {bit a} {bit b} {num n} = {bit (canExpire a b n)}"
  for a in bools do for b in bools do
    IO.println s!"asks {bit a} {bit b} = {bit (asksClock a b)}"
    IO.println s!"accepts {bit a} {bit b} = {bit (acceptsResult a b)}"
    for c in bools do
      IO.println s!"over {bit a} {bit b} {bit c} = {bit (isOver a b c)}"
