/- [MATH-CODE-TREE-AGREES] A parameter bound again: the walk goes on with the new value. The generator has to refuse this
   source, or its Rust has to answer what Lean answers. -/
namespace lean.TreeHole

def startsAgain (n : UInt32) (other xs : List UInt32) : UInt32 :=
  match xs with
  | [] => n
  | x :: rest =>
    let n := x
    startsAgain n other rest

end lean.TreeHole
