/- [MATH-CODE-TREE-AGREES] A walk gives a parameter a new value that no one else holds, or the value of another parameter that stays: Rust once borrowed the one and moved the other. -/
namespace lean.TreeHole

def before (seen xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => seen ++ (x :: before [x] rest)

def previous (last : String) (xs : List String) : List String :=
  match xs with
  | [] => []
  | x :: rest => last :: previous x rest

def doubled (text : String) (rows : List (String × UInt32)) : String :=
  match rows with
  | [] => "."
  | row :: rest => text ++ doubled (text ++ text) rest

def handedOver (one two : String) (xs : List UInt32) : String :=
  match xs with
  | [] => one
  | x :: rest => if x == 3 then handedOver two two rest else one ++ handedOver one (toString x) rest

def tailBehind (known xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => known
  | x :: rest => match known with
    | [] => x :: tailBehind [x, x] rest
    | first :: others => first :: tailBehind (known ++ others) rest

end lean.TreeHole
