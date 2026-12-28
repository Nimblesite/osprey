/- [MATH-CODE-TREE-AGREES] Two lists of pairs joined: a `BTreeMap` would lose a name that both have. -/
namespace lean.TreeHole

def joined (first more : List (String × UInt32)) : List (String × UInt32) := first ++ more

end lean.TreeHole
