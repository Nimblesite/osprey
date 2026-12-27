/- [MATH-CODE-TREE-AGREES] A function parameter applied to its own answer. The generator has to refuse this source, or its
   Rust has to answer what Lean answers. -/
namespace lean.TreeHole

def twiceEach (f : UInt32 → UInt32) (xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => f (f x) :: twiceEach f rest

end lean.TreeHole
