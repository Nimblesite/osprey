/- [MATH-CODE-TREE-AGREES] A walk along a list of pairs that gives every one the same name. -/
namespace lean.TreeHole

def sameName (rows : List (String × UInt32)) : List (String × UInt32) :=
  match rows with
  | [] => []
  | (_, x) :: rest => ("a", x) :: sameName rest

end lean.TreeHole
