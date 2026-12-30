namespace Fz

def f (a : Bool) (xs : List Bool) : String := match xs with
  | [] => toString a
  | x :: rest => toString x ++ (if x then f x rest else f a rest)

end Fz
