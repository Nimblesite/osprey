import ast_node
import decimal
/-!
[INT-COMPARE-CODE] [CORRECT-BY-CONSTRUCTION] [MATH-CODE-TREE] What the compiler writes for a comparison of two `int`s of which
the program names at least one, such as `x < 42`.

`osprey-codegen`'s build writes `compare_code.rs` from this file. `gen_binary` hands it the node of the syntax tree and puts the
line that it answers into the program, so no hand-written code of the generator reads the number.
-/

namespace codegen.CompareCode

/-- LLVM's name for a comparison of two signed words. Nothing for an operator that is no comparison. -/
def predicate (op : String) : String :=
  match op with
  | "==" => "eq"
  | "!=" => "ne"
  | "<" => "slt"
  | "<=" => "sle"
  | ">" => "sgt"
  | ">=" => "sge"
  | _ => ""

/-- The number that the program writes on this side, as the text of LLVM IR. Nothing when it writes none there. -/
def literal (side : Expr) : String :=
  match side with
  | .integer value => decimal value
  | _ => ""

/-- One side of the comparison: the number written there, or the register `held`, whose name has no `%` here. -/
def operand (side : Expr) (held : String) : String :=
  let number := literal side
  if number.isEmpty then "%" ++ held else number

/-- The line that puts into `register` whether `left op right` holds. -/
def compareSides (op : String) (left right : Expr) (register held : String) : Option String :=
  let code := predicate op
  let first := literal left
  let second := literal right
  if code.isEmpty || (first.isEmpty && second.isEmpty) then none
  else some (register ++ " = icmp " ++ code ++ " i64 " ++ operand left held ++ ", " ++ operand right held)

/-- The line that puts into `register` whether the comparison `node` holds. Nothing when `node` is no comparison or names no
number. -/
def compareWritten (node : Expr) (register held : String) : Option String :=
  match node with
  | .binary op left right _ => compareSides op left right register held
  | _ => none

end codegen.CompareCode
