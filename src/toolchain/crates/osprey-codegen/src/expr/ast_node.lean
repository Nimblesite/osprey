/-!
[INT-COMPARE-CODE] [MATH-CODE-TREE] The nodes of the syntax tree that the compiler's Lean sources look at. The Rust generated
from such a source takes `osprey_ast::Expr` itself, so Rust's compiler checks that the names and the fields here are the real
ones. `other` stands for every node that no source here looks at.
-/

/-- An expression of a parsed program. -/
inductive Expr where
  | integer (value : Int64)
  | binary (op : String) (left right : Expr) (position : Option UInt32)
  | other
