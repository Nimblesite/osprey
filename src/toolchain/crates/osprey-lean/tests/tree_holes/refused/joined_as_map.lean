/- [MATH-CODE-TREE-AGREES] Two joined lists where a `Map` is expected. -/
namespace lean.TreeHole

def f (xs ys : List (String × UInt32)) : Map UInt32 none := xs ++ ys

end lean.TreeHole
