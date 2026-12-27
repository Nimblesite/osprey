/- [MATH-CODE-TREE-AGREES] A list given to a definition that takes a `Map`. -/
namespace lean.TreeHole

def g (xs : Map UInt32 none) : Map UInt32 none := xs

def f (xs : List (String × UInt32)) : Map UInt32 none := g xs

end lean.TreeHole
