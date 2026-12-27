/- [MATH-CODE-TREE-AGREES] An `if` that starts a line ends the statement in Rust, whatever operator comes behind it. -/
namespace lean.TreeHole

def all (on off : Bool) (xs : List UInt32) : Bool :=
  match xs with
  | [] => on
  | x :: rest => if x == 1 then (if on then off else true) && off else all off on rest

def alike (on : Bool) (a b : UInt32) : Bool := (if on then a else b) == b

def nothingInside (on : Bool) (xs : List UInt32) : List UInt32 :=
  xs ++ (if on then [] else [1]) ++ ([] ++ []) ++ (if on then [] else [])

end lean.TreeHole
