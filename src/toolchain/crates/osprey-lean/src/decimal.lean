/-!
[MATH-CODE-TREE] The decimal text of a signed word. `toString` of an `Int64` writes the same text, but Lean hides how its core
library joins the sign to the digits, so nothing can be proved about it. A tree source writes `decimal n`, and the Rust is
`n.to_string()`.
-/

/-- The digits of `n`, behind a `-` where `n` is below zero. -/
def decimal (n : Int64) : String :=
  if n.toInt < 0 then "-" ++ toString n.toInt.natAbs else toString n.toInt.natAbs
