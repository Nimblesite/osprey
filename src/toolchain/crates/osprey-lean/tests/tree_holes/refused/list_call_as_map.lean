/- [MATH-CODE-TREE-AGREES] Lean turns the list a definition answers into a `Map`. -/
namespace lean.TreeHole

def same (xs : List (String × UInt32)) : List (String × UInt32) := xs

def f (xs : List (String × UInt32)) : Map UInt32 none := same xs

end lean.TreeHole
