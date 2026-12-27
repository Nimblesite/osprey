/-! [INT-COMPARE-CODE] What a line `%r = icmp slt i64 %a, 42` of LLVM IR computes, read from its text alone. It knows nothing of
the code that writes such a line. -/
namespace LineReader

/-- What stands in `text` behind `start`. -/
def after : (start text : List Char) → Option (List Char)
  | [], text => some text
  | a :: start, b :: text => if a = b then after start text else none
  | _ :: _, [] => none

/-- The number whose digits are `soFar` and then `text`. -/
def digits (soFar : Nat) : List Char → Option Nat
  | [] => some soFar
  | c :: rest => if c.isDigit then digits (soFar * 10 + (c.toNat - 48)) rest else none

/-- A decimal number, if a signed 64-bit word holds it. -/
def word (text : List Char) : Option (BitVec 64) :=
  let number : Option Int := match text with
    | [] => none
    | ['-'] => none
    | '-' :: rest => (digits 0 rest).map fun n => -(n : Int)
    | rest => (digits 0 rest).map fun n => (n : Int)
  number.bind fun n => if (BitVec.ofInt 64 n).toInt = n then some (.ofInt 64 n) else none

/-- One operand: the register `held`, which holds `x`, or a number. -/
def operand (held : List Char) (x : BitVec 64) (text : List Char) : Option (BitVec 64) :=
  if text = '%' :: held then some x else word text

/-- Both operands, with `, ` between them. -/
def operands (held : List Char) (x : BitVec 64) (text : List Char) : Option (BitVec 64 × BitVec 64) :=
  match after ('%' :: held ++ [',', ' ']) text with
  | some right => (operand held x right).map fun b => (x, b)
  | none => do
    let a ← word (text.takeWhile (· ≠ ','))
    let right ← after [',', ' '] (text.dropWhile (· ≠ ','))
    return (a, ← operand held x right)

/-- LLVM's comparisons of two words, as the Language Reference defines them. -/
def comparisons : List (String × (BitVec 64 → BitVec 64 → Bool)) :=
  [("eq", fun a b => a == b), ("ne", fun a b => a != b),
   ("slt", BitVec.slt), ("sle", BitVec.sle), ("sgt", fun a b => b.slt a), ("sge", fun a b => b.sle a),
   ("ult", BitVec.ult), ("ule", BitVec.ule), ("ugt", fun a b => b.ult a), ("uge", fun a b => b.ule a)]

/-- What `text`, which begins at the name of a comparison, answers if that comparison is `one`. -/
def compared (held : List Char) (x : BitVec 64) (text : List Char) (one : String × (BitVec 64 → BitVec 64 → Bool)) :
    Option Bool :=
  (after (one.1.data ++ " i64 ".data) text).bind fun rest =>
    (operands held x rest).map fun (a, b) => one.2 a b

/-- What `line` puts into `register` when `%held` holds `x`. Nothing when it is no comparison of two such words. -/
def answer (line register held : String) (x : BitVec 64) : Option Bool :=
  (after (register.data ++ " = icmp ".data) line.data).bind fun rest =>
    comparisons.findSome? (compared held.data x rest)

end LineReader
