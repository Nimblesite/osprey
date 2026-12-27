import wait_rules
/-! [MATH-CODE-C] What Lean itself computes for every wait rule, on every combination of
the values below. `rules-agree.sh` prints the same table from the generated C and the two
have to be the same text. -/
open runtime.WaitRules

def nums : List Int64 := [-9223372036854775808, -9223372036854775807, -1000, -1, 0, 1, 2, 999, 1000,
  4294967296, 4611686018427387904, 9223372036854775806, 9223372036854775807]

def num (n : Int64) : String := toString n.toInt

def main : IO Unit := do
  for x in nums do for y in nums do
    IO.println s!"cutoff {num x} {num y} = {num (cutoffMs x y)}"
    IO.println s!"left {num x} {num y} = {num (msLeft x y)}"
    IO.println s!"sleep {num x} {num y} = {num (sleepMs x y)}"
    for z in nums do
      IO.println s!"window {num x} {num y} {num z} = {num (windowLeft x y z)}"
