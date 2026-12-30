namespace Fz

def f (xs : List (String × UInt32)) : List (String × UInt32) :=
  match xs with
  | [] => []
  | x :: rest => x :: f rest

end Fz
