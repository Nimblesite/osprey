/- [MATH-CODE-TREE-AGREES] A tree that may hold itself: Rust needs a `Box` there. The generator has to refuse this source, or its
   Rust has to answer what Lean answers. -/
namespace lean.TreeHole

inductive Chain where
  | link (id : UInt32) (next : Option Chain)

def headOf (chain : Chain) : UInt32 :=
  match chain with
  | .link id _ => id

end lean.TreeHole
