/- [MATH-CODE-TREE-AGREES] A name bound twice: `rest` is no longer what is left of the list. The generator has to refuse this source, or its Rust has to answer what Lean answers. -/
namespace lean.TreeHole

def skipping (other xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest =>
    let rest := (if x == 1 then other else rest)
    [x] ++ (if rest.isEmpty then [] else rest)

end lean.TreeHole
