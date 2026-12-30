namespace Fz

def f (acc xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => acc
  | x :: rest => acc ++ f acc rest

end Fz
