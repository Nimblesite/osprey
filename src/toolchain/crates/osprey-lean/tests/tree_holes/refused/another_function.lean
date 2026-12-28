/- [MATH-CODE-TREE-AGREES] A walk that goes on with another function: Rust holds the one it was given. -/
namespace lean.TreeHole

def picked (one two : UInt32 → Bool) (xs : List UInt32) : List Bool :=
  match xs with
  | [] => []
  | x :: rest => one x :: picked two one rest

end lean.TreeHole
