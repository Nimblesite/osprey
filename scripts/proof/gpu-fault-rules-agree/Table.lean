import gpu_fault_rules
/-! [MATH-CODE-C] What Lean itself computes for every GPU fault rule, on every combination
of the values below. `rules-agree.sh` prints the same table from the generated C and the
two have to be the same text. -/
open runtime.GpuFaultRules

def nums : List Int64 := [-9223372036854775808, -9223372036854775807, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7,
  1073741822, 1073741823, 1073741824, 4294967294, 4294967295, 4294967296, 9223372036854775806, 9223372036854775807]

def num (n : Int64) : String := toString n.toInt
def bit (b : Bool) : String := if b then "1" else "0"

def main : IO Unit := do
  IO.println s!"most {num chunkMax}"
  IO.println s!"none {num noFault}"
  for x in nums do
    IO.println s!"kind {num x} = {num (kindOf x)}"
    IO.println s!"faulted {num x} = {bit (faulted x)}"
    IO.println s!"refusal {num x} = {num (refusal x)}"
    for y in nums do
      IO.println s!"word {num x} {num y} = {num (faultWord x y)}"
      for fails in [false, true] do
        IO.println s!"lanes {num x} {num y} {bit fails} = {num (chunkLanes x y fails)}"
