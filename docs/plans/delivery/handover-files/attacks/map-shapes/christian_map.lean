import sorted_map
namespace Fz
def bug (flag : Bool) {before : Option String} (xs : Map UInt32 before) : Map UInt32 before :=
  match xs with
  | .empty => .empty
  | .entry n v b rest => .entry n v b (if flag then bug false rest else bug true rest)
end Fz
