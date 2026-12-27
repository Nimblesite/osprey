/- [MATH-CODE-TREE-AGREES] A text, a list or a tree taken apart inside a constructor. The generator has to refuse this source, or its
   Rust has to answer what Lean answers. -/
namespace lean.TreeHole

inductive Tree where
  | leaf (id : UInt32)
  | node (name : String) (kids : List Tree)
  | pair (left : Tree) (right : Tree)
  | table (rows : List (String × Tree)) (flag : Bool)

def deepPattern (t : Tree) : UInt32 :=
  match t with
  | .pair (.leaf 0) (.leaf b) => b
  | .pair (.leaf a) _ => a
  | .pair _ (.leaf b) => b
  | .node "a" [] => 1
  | .node _ (.leaf a :: _) => a
  | .node name _ => if name == "b" then 2 else 3
  | .table _ false => 4
  | .table _ _ => 5
  | .pair _ _ => 6
  | .leaf _ => 7

end lean.TreeHole
