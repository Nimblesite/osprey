import sorted_map
/- [MATH-CODE-TREE-AGREES] A list that a `match` takes apart where it is worked out, and names for the whole of a list, a text and a lookup. -/
namespace lean.TreeHole

def firstOf (all : Bool) (xs : List UInt32) : UInt32 :=
  match (if all then xs else [7]) with
  | [] => 0
  | x :: _ => x

def orWhole (xs : List UInt32) : List UInt32 :=
  match xs ++ [1, 2] with
  | [] => []
  | whole => whole

def orText (s : String) : String :=
  match s ++ "b" with
  | "ab" => ""
  | whole => whole

def orFound (m : Map String none) (s : String) : Option String :=
  match m.lookup s with
  | none => some s
  | found => found

end lean.TreeHole
