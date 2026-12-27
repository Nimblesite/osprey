import process_rules
/-! [MATH-CODE-C] What Lean itself computes for every process rule, on every combination of
the boundary values below. `rules-agree.sh` prints the same table from the generated C and
the two have to be the same text. -/
open runtime.ProcessRules

def bools : List Bool := [false, true]
def nums : List Int64 := [-9223372036854775808, -9223372036854775807, -9, -2, -1, 0, 1, 2, 3, 4, 9, 15,
  127, 128, 255, 256, 9223372036854775806, 9223372036854775807]

def bit (b : Bool) : String := if b then "1" else "0"
def num (n : Int64) : String := toString n.toInt

def main : IO Unit := do
  for a in bools do for b in bools do
    IO.println s!"replace {bit a} {bit b} = {bit (guardReplace a b)}"
    for c in bools do
      IO.println s!"kill {bit a} {bit b} {bit c} = {num (processKillOutcome a b c)}"
      for d in bools do
        IO.println s!"add {bit a} {bit b} {bit c} {bit d} = {bit (treeShouldAdd a b c d)}"
        for e in bools do for x in nums do
          IO.println s!"stdio {num x} {bit a} {bit b} {bit c} {bit d} {bit e} = {num (stdioModeKind x a b c d e)}"
  for x in nums do
    IO.println s!"reap {num x} = {num (processReapAction x)}"
    for a in bools do
      IO.println s!"freed {num x} {bit a} = {bit (processRecordFreed x a)}"
      IO.println s!"signal {bit a} {num x} = {num (captureSignalOutcome a x)}"
    for y in nums do
      IO.println s!"live {num x} {num y} = {bit (processHandleLive x y)}"
      IO.println s!"room {num x} {num y} = {bit (guardHasRoom x y)}"
      for a in bools do
        IO.println s!"status {bit a} {num x} {num y} = {num (captureStatusOutcome a x y)}"
        IO.println s!"tail {num x} {num y} {bit a} = {bit (captureTailMore x y a)}"
        IO.println s!"freeze {bit a} {num x} {num y} = {bit (treeFreezeMore a x y)}"
        for b in bools do for z in nums do
          IO.println s!"exit {bit a} {num x} {bit b} {num y} {num z} = {num (processExitStatus a x b y z)}"
