/- [MATH-CODE-TREE-AGREES] The walk pushes on one way through an `if` under a `let`, and the list to push to was never declared. -/
namespace lean.TreeHole

def kept (xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => let y := x == 1; if y then kept rest else x :: kept rest

end lean.TreeHole
