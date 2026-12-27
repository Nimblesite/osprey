/- [MATH-CODE-TREE-AGREES] A pair is taken apart by a `let` in Rust, which no closure, test or operand can start with. -/
namespace lean.TreeHole

def numbers (rows : List (String × UInt32)) : List UInt32 :=
  match rows with
  | [] => []
  | row :: rest => (match row with | (_, n) => n) :: numbers rest

def isOne (row : String × UInt32) : UInt32 := if (match row with | (_, n) => n == 1) then 2 else 3

def either (row : String × UInt32) (on : Bool) : Bool := (match row with | (name, n) => name == "a" && n == 0) || on

end lean.TreeHole
