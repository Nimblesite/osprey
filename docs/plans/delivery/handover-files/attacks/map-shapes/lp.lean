namespace Fz
def f (xs : List (String × UInt32)) (k : String) : UInt32 :=
  match xs.lookup k with
  | some v => v
  | none => 9
end Fz
