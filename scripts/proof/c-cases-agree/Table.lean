import c_cases
/-! [MATH-CODE-C] What Lean itself computes for each thing the C target writes, on every pair of the values below: negative
numbers, and shift counts below 0 and above 63 among them. `rules-agree.sh` prints the same table from the generated C and
the two have to be the same text. -/
open Cases

def nums : List Int64 :=
  [-9223372036854775808, -9223372036854775807, -4294967296, -65, -64, -63, -7, -2, -1, 0, 1, 2, 62, 63, 64, 65, 99, 127, 128,
   4294967296, 9223372036854775807]

def num (n : Int64) : String := toString n.toInt

-- Compiled Lean divides with the processor's own instruction, which stops at the least number by -1. The kernel says what
-- that quotient is.
example : quotient least (-1) = least := by decide

def main : IO Unit := do
  for a in nums do for b in nums do
    let answers := [mix a b, choose (a > b) a b, same a b, shiftedLeft a b, shiftedRight a b]
    IO.println s!"{num a} {num b} = {" ".intercalate (answers.map num)} {if between a b then 1 else 0}"
    unless a == least && b == -1 do IO.println s!"quotient {num a} {num b} = {num (quotient a b)} {num (pick a b)}"
