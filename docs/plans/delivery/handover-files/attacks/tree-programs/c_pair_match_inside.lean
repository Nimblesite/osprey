namespace Fz

def f (xs : List (String × UInt32)) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => (match x with | (_, n) => n) :: f rest

end Fz
