namespace Fz

def f (m : List (String × UInt32)) (xs : List String) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => match m.lookup x with
    | none => f m rest
    | some n => n :: (if n == 1 then f m rest else 0 :: f [(x, n)] rest)

end Fz
