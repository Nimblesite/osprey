/- [MATH-CODE-TREE-AGREES] More than one item taken off a list in one pattern. The generator has to refuse this source, or its
   Rust has to answer what Lean answers. -/
namespace lean.TreeHole

def listEnds (xs : List UInt32) : UInt32 :=
  match xs with
  | [] => 0
  | x :: [] => x
  | x :: y :: [] => if x == y then 7 else 8
  | _ :: _ :: z :: _ => z

end lean.TreeHole
