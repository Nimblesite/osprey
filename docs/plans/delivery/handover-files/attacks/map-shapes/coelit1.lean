import sorted_map
namespace Fz
def g (m : Map UInt32 none) : Bool :=
  match m.lookup "b" with
  | some v => v == 2
  | none => false
def f (n : UInt32) : Bool := g [("b", n), ("a", 1), ("b", 2)]
end Fz
