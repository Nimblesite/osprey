/- [MATH-CODE-TREE-AGREES] A list of pairs built backwards keeps that order. -/
namespace lean.TreeHole

def backwards (found rows : List (String × UInt32)) : List (String × UInt32) :=
  match rows with
  | [] => found
  | row :: rest => backwards (row :: found) rest

def namesOf (rows : List (String × UInt32)) : List String :=
  match rows with
  | [] => []
  | (name, _) :: rest => name :: namesOf rest

def namesBackwards (rows : List (String × UInt32)) : List String := namesOf (backwards [] rows)

end lean.TreeHole
