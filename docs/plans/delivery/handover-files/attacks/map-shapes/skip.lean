import sorted_map
namespace Fz
def f (on : Bool) {before : Option String} (xs : Map UInt32 before) (ys : Map UInt32 before) : Map UInt32 before :=
  match xs with
  | .empty => ys
  | .entry n v b rest => if on then .entry n v b .empty else ys
end Fz
