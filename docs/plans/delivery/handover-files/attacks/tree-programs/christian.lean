namespace Fz

def bug (flag : Bool) (xs : List UInt32) : List UInt32 :=
  match xs with
  | [] => []
  | x :: rest => x :: (if flag then bug false rest else bug true rest)

end Fz
