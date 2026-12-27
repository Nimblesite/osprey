/- [MATH-CODE-TREE-AGREES] Lean ends an inner `match` at an arm that stands left of its first one. The generator has to
   refuse this source, or its Rust has to answer what Lean answers. -/
namespace lean.TreeHole

def nested (a b : UInt32) : UInt32 :=
  match a with
  | 0 => match b with
    | 1 => 10
    | _ => 11
  | _ => 20

end lean.TreeHole
