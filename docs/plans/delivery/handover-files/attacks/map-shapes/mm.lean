import sorted_map
namespace Fz
def g {before : Option String} (xs : Map UInt32 before) : UInt32 :=
  match xs with
  | .empty => 0
  | .entry _ v _ rest => if v == 0 then g rest else v
def f (on : Bool) {before : Option String} (xs : Map (Map UInt32 none) before) : Map (Map UInt32 none) before :=
  match xs with
  | .empty => .empty
  | .entry n v b rest => let z := g v; if z == 1 then .entry n (if on then .empty else v) b (f false rest) else .entry n v b (f on rest)
end Fz
