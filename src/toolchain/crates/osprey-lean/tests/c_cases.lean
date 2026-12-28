/-! [MATH-CODE-C] One definition for each thing the C target writes. `c_target.rs`
compiles the C made from this file and holds it to Rust's own integer
operations on every pair of the boundary values, and `c-cases-agree` to what
Lean itself answers. -/

namespace Cases

/-- A constant: a macro in C. -/
def least : Int64 := -9223372036854775808

/-- Signed `+`, `-` and `*` wrap. -/
def mix (a b : Int64) : Int64 := a * b + a - b

/-- `/` answers 0 for a zero divisor and wraps the least integer by -1. -/
def quotient (a b : Int64) : Int64 := a / b

/-- Comparisons under `&&` and `||`. -/
def between (a b : Int64) : Bool := (a <= b && b < 100) || a == least || a != b && a > b && b >= 0

/-- A `let`, a nested `if` and a call. -/
def pick (a b : Int64) : Int64 :=
  let gap := a - b
  if between a b then gap * gap else if gap < 0 then quotient a b else mix b a

/-- A `let` whose value is an `if`, and a parameter nobody reads. -/
def choose (flag : Bool) (a unused : Int64) : Int64 :=
  let step := if flag then a + 1 else a - 1
  step * 2

/-- An `if` whose test is an equality: clang refuses one in two parentheses. -/
def same (a b : Int64) : Int64 :=
  if a == b then 1 else 0

/-- Lean shifts by the count modulo 64, also when it is negative. -/
def shiftedLeft (a b : Int64) : Int64 := a <<< b

/-- The sign fills the places that a shift to the right leaves free. -/
def shiftedRight (a b : Int64) : Int64 := a >>> b

end Cases
