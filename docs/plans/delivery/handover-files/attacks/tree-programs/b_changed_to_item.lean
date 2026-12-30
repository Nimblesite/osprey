namespace Fz

def f (last : String) (xs : List String) : List String :=
  match xs with
  | [] => []
  | x :: rest => last :: f x rest

end Fz
