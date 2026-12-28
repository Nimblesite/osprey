/- [MATH-CODE-TREE-AGREES] Lean turns a list into a `Map` by itself; Rust does not. -/
namespace lean.TreeHole

def f (xs : List (String × UInt32)) : Map UInt32 none := xs

end lean.TreeHole
