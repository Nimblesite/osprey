namespace Fz

def each (f : UInt32 → List UInt32) (on : Bool) (xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => f 9
  | x :: rest => f x ++ (let y := f x; if y.isEmpty then each f on rest else x :: (if on then each f false rest else y))

end Fz
