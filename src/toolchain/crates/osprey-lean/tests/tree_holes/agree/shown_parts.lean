/- [MATH-CODE-TREE-AGREES] What `toString` reads needs no text around it. -/
namespace lean.TreeHole

def g (x : UInt32) : UInt32 := x

def f (x : UInt32) (b : Bool) : String := "a" ++ toString (x == 1) ++ toString (g x) ++ toString (!b)

end lean.TreeHole
