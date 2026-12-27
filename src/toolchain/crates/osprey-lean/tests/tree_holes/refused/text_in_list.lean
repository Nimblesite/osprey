/- [MATH-CODE-TREE-AGREES] A text in the pattern of a list. The generator has to refuse this source, or its
   Rust has to answer what Lean answers. -/
namespace lean.TreeHole

def restOf (names : List String) : List String :=
  match names with
  | "a" :: rest => rest ++ ["a"]
  | _ => names

end lean.TreeHole
