/- [MATH-CODE-TREE-AGREES] Lean turns a list that is a definition of its own into a `Map`. -/
namespace lean.TreeHole

def rows : List (String × UInt32) := [("b", 1), ("a", 2)]

def f : Map UInt32 none := rows

end lean.TreeHole
