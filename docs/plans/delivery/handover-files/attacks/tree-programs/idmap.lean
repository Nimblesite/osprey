namespace Fz

def same (xs : List (String × UInt32)) : List (String × UInt32) :=
  match xs with
  | [] => []
  | x :: rest => x :: same rest

end Fz
