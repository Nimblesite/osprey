/- [MATH-CODE-TREE-AGREES] A walk that puts its pairs before another list of them. -/
namespace lean.TreeHole

def named (id : UInt32) (names : List String) (old : List (String × UInt32)) : List (String × UInt32) :=
  match names with
  | [] => old
  | name :: rest => (name, id) :: named id rest old

end lean.TreeHole
