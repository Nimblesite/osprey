import list_rules
/-! [MATH-CODE-C] What Lean itself computes for every list rule, on every combination of
the boundary values below. `list-rules-agree.sh` prints the same table from the generated C
and the two have to be the same text. -/
open runtime.ListRules

def bools : List Bool := [false, true]
def wide : List Int64 := [-9223372036854775808, -2, -1, 0, 1, 2, 3, 4, 31, 32, 33, 63, 64, 65, 1023,
  1024, 1025, 4095, 4096, 4097, 1073741822, 1073741823, 1073741824, 2147483647, 4294967296,
  9223372036854775807]
def few : List Int64 := [-9223372036854775808, -1, 0, 1, 31, 32, 33, 9223372036854775807]

def bit (b : Bool) : String := if b then "1" else "0"
def num (n : Int64) : String := toString n.toInt

def main : IO Unit := do
  for own in wide do IO.println s!"share {num own} = {num (ownAfterShare own)}"
  for a in bools do for b in bools do
    IO.println s!"append {bit a} {bit b} = {num (ownAfterAppend a b)}"
    IO.println s!"prepend {bit a} {bit b} = {num (ownAfterPrepend a b)}"
  for a in bools do for b in bools do for c in bools do for own in few do for n in wide do
    IO.println s!"tail {bit a} {bit b} {bit c} {num own} {num n} = {bit (canFillTail a b c own n)}"
    IO.println s!"chunk {bit a} {bit b} {bit c} {num own} {num n} = {bit (canAppendChunk a b c own n)}"
    IO.println s!"flat {bit a} {bit b} {bit c} {num own} {num n} {num own} = {bit (canFillFlat a b c n n own)}"
  for a in bools do for b in bools do for c in bools do for d in bools do for e in bools do for own in wide do
    IO.println s!"front {bit a} {bit b} {bit c} {num own} {bit d} {bit e} = {bit (canFillFront a b c own d e)}"
  for x in wide do for y in wide do
    IO.println s!"slice {num x} {num y} = {num (sliceBound x y)}"
    for z in few do for a in bools do
      IO.println s!"concat {num x} {num y} {num z} {bit a} = {bit (concatUsesAppend x y z a)}"
  for cap in wide do IO.println s!"next {num cap} = {num (flatNextCap cap)}"
  for a in bools do for b in bools do for c in bools do for own in few do for x in few do for y in few do
    IO.println s!"fill {bit a} {bit b} {bit c} {num own} {num x} {num y} = {bit (canFillFlat a b c own x y)}"
    IO.println s!"drop {bit a} {bit b} {bit c} {num own} {num x} {num y} = {bit (canDropFlatInPlace a b c own x y)}"
    for z in few do for w in few do
      IO.println s!"join {bit a} {bit b} {bit c} {num own} {num x} {num y} {num z} {num w} = {num (canConcatFlatInPlace a b c own x y z w)}"
  for x in wide do for y in wide do
    IO.println s!"window {num x} {num y} = {num (chunkFrom x y)} {num (chunkTo x y)}"
    IO.println s!"start {num x} {num y} = {num (chunkStart x y)}"
  for x in wide do for y in wide do for z in wide do
    IO.println s!"readable {num x} {num y} {num z} = {bit (chunkReadable x y z)}"
