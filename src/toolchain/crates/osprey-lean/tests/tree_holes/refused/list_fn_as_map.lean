/- [MATH-CODE-TREE-AGREES] Lean turns the list a function parameter answers into a `Map`. -/
namespace lean.TreeHole

def f (g : UInt32 → List (String × UInt32)) (x : UInt32) : Map UInt32 none := g x

end lean.TreeHole
