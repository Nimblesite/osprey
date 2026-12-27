/- [MATH-CODE-TREE-AGREES] An arm that reads again what the matched value is worked out from. -/
namespace lean.TreeHole

def again (names : List String) : List String :=
  let kept := names ++ ["a"]
  match [kept] with
  | [] => []
  | whole => kept ++ (match whole with | [] => [] | first :: _ => first)

end lean.TreeHole
