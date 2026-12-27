/- [MATH-CODE-TREE-AGREES] A walk over a map that gives two entries one name. The generator has to refuse this source, or its Rust has to answer what Lean answers. -/
namespace lean.TreeHole

def sameName (rows : List (String × UInt32)) : List (String × UInt32) :=
  match rows with
  | [] => []
  | (_, x) :: rest => ("a", x) :: sameName rest

end lean.TreeHole
