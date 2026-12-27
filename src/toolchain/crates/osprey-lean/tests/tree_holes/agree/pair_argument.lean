/- [MATH-CODE-TREE-AGREES] A pair handed to another definition: written out, from a `let` and from a list. -/
namespace lean.TreeHole

def number (row : String × UInt32) : UInt32 := match row with
  | (_, n) => n

def written (n : UInt32) : UInt32 := number ("a", n)

def bound (n : UInt32) : UInt32 := let row := ("a", n); number row

def same (row : String × UInt32) : String × UInt32 := row

def copied (rows : List (String × UInt32)) : List (String × UInt32) :=
  match rows with
  | [] => []
  | row :: rest => same row :: copied rest

end lean.TreeHole
