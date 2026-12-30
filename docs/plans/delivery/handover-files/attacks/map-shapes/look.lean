import sorted_map
namespace Fz
def f (m : Map (List UInt32) none) (k : String) : List UInt32 :=
  match m.lookup k with
  | some v => v ++ [1]
  | none => []
end Fz
