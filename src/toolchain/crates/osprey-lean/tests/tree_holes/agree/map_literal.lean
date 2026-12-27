/- [MATH-CODE-TREE-AGREES] A written list that holds one name twice. -/
namespace lean.TreeHole

def rows (name other : String) (x y : UInt32) : List (String × UInt32) := [(name, x), (other, y)]

end lean.TreeHole
