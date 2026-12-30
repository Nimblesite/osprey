namespace Fz

def f (xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => let y := x == 1; if y then f rest else x :: f rest

end Fz
