/- [MATH-CODE-TREE-AGREES] `::` outside a walk. -/
namespace lean.TreeHole

def put (name : String) (x : UInt32) (old : List (String × UInt32)) : List (String × UInt32) := (name, x) :: old

end lean.TreeHole
