/- [MATH-CODE-TREE-AGREES] An empty list and a large number in a comparison: nothing else there says their types to Rust. -/
namespace lean.TreeHole

def isNothing (x : UInt32) : Bool := [[x], [x, x]] != [] && [] != [x]

def most : Bool := 4294967295 == 4294967295

def shownMost : String := toString 4294967295

end lean.TreeHole
