/-! [MATH-CODE-TREE-AGREES] Lean's core library hides how it writes a number below zero, so a source says `decimal n`. -/
namespace lean.NumberShownByToString

def shown (n : Int64) : String := toString n

end lean.NumberShownByToString
