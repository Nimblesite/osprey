/- [MATH-CODE-TREE-AGREES] A comparison of truth values: Rust binds `==` tighter than `||`, and `x || y == z` is another answer. -/
namespace lean.TreeHole

def eitherIs (x y z : Bool) : Bool := (x || y) == z

def bothAre (x y z : Bool) : Bool := (x && y) != (!z)

def sameTwice (x y z : Bool) : Bool := (x == y) == (z != x)

end lean.TreeHole
