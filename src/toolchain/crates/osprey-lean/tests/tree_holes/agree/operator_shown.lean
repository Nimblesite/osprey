/- [MATH-CODE-TREE-AGREES] `toString` of a comparison outside a text: a method binds tighter than any operator. -/
namespace lean.TreeHole

def shown (x : UInt32) (b : Bool) : List String := [toString (x == 1 || b), toString (!b)]

end lean.TreeHole
