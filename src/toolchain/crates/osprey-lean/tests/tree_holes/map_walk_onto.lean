/- [MATH-CODE-TREE-AGREES] A walk that puts its entries before another map. The generator has to refuse this source, or its Rust has to answer what Lean answers. -/
namespace lean.TreeHole

def named (id : UInt32) (names : List String) (old : List (String × UInt32)) : List (String × UInt32) :=
  match names with
  | [] => old
  | name :: rest => (name, id) :: named id rest old

end lean.TreeHole
