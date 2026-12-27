/- [MATH-CODE-TREE-AGREES] A map built backwards is read in the order of its names, not in the order Lean put them. The generator has to refuse this source, or its Rust has to answer what Lean answers. -/
namespace lean.TreeHole

def backwards (found rows : List (String × UInt32)) : List (String × UInt32) :=
  match rows with
  | [] => found
  | row :: rest => backwards (row :: found) rest

def namesOf (rows : List (String × UInt32)) : List String :=
  match rows with
  | [] => []
  | (name, _) :: rest => name :: namesOf rest

def namesBackwards (rows : List (String × UInt32)) : List String := namesOf (backwards [] rows)

end lean.TreeHole
