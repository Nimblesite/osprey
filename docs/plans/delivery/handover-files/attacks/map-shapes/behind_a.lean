import sorted_map
namespace Fz
def f (xs : Map UInt32 (some "a")) : UInt32 :=
  match xs with
  | .empty => 0
  | .entry _ v _ _ => v
end Fz
