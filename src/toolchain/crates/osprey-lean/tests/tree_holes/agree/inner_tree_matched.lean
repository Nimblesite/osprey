/- [MATH-CODE-TREE-AGREES] A tree inside a tree, which stands in a `Box`, matched, compared and handed on. -/
namespace lean.TreeHole

inductive Shape where
  | dot (size : UInt32)
  | both (one two : Shape)
deriving BEq

def leftDot (shape : Shape) : Bool :=
  match shape with
  | .both one _ => (match one with | .dot _ => true | _ => false)
  | _ => false

def twin (shape : Shape) : Bool :=
  match shape with
  | .both one two => one == two
  | _ => false

def turned (shape : Shape) : Shape :=
  match shape with
  | .both one two => .both two one
  | other => other

def leftOfTurned (shape : Shape) : Shape :=
  match turned shape with
  | .both one _ => one
  | other => other

end lean.TreeHole
