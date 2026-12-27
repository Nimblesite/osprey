/- [MATH-CODE-TREE-AGREES] Putting an entry before a list that becomes a map. The generator has to refuse this source, or its Rust has to answer what Lean answers. -/
namespace lean.TreeHole

def put (name : String) (x : UInt32) (old : List (String × UInt32)) : List (String × UInt32) := (name, x) :: old

end lean.TreeHole
