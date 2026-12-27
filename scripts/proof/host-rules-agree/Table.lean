import host_rules
/-! [MATH-CODE-C] What Lean itself computes for every host rule, on every combination of
the boundary values below. `rules-agree.sh` prints the same table from the generated C and
the two have to be the same text. -/
open runtime.HostRules

def bools : List Bool := [false, true]
def nums : List Int64 := [-9223372036854775808, -9223372036854775807, -65536, -20, -2, -1, 0, 1, 2, 3,
  7, 20, 21, 44, 54, 65535, 65536, 65537, 4294967298, 4611686018427387904, 9223372036854775806,
  9223372036854775807]

def bit (b : Bool) : String := if b then "1" else "0"
def num (n : Int64) : String := toString n.toInt

def main : IO Unit := do
  for a in bools do for b in bools do
    IO.println s!"mode {bit a} {bit b} = {num (winModeBits a b)}"
  for x in nums do
    IO.println s!"random {num x} = {bit (randomCountOk x)}"
    IO.println s!"buffer {num x} = {num (randomBufferBytes x)}"
    for y in nums do
      IO.println s!"index {num x} {num y} = {bit (ffiIndexOk x y)}"
      for z in nums do
        IO.println s!"absent {num x} {num y} {num z} = {bit (pathAbsentOf x y z)}"
        IO.println s!"failure {num x} {num y} {num z} = {num (pathFailureOf x y z)}"
        IO.println s!"span {num x} {num y} {num z} = {bit (ffiValidSpan x y z)}"
