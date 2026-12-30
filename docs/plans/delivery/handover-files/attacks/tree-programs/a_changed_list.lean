namespace Fz

def f (seen xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => x :: f [x] rest

end Fz
