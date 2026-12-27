/- [MATH-CODE-TREE-AGREES] Joining two lists that become maps: Lean finds the first entry of a name, `extend` keeps the last. The generator has to refuse this source, or its Rust has to answer what Lean answers. -/
namespace lean.TreeHole

def joined (first more : List (String × UInt32)) : List (String × UInt32) := first ++ more

end lean.TreeHole
