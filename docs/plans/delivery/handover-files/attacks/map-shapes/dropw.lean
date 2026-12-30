import sorted_map
namespace Fz
def f (k : String) {before : Option String} (xs : Map UInt32 before) : List String :=
  match xs with
  | .empty => []
  | .entry n v _ rest => if n == k then f k rest else let w := v == 1; if w then [n] ++ f n rest else n :: f k rest
end Fz
